//! What the database says of what plays: the videos that hold Parts of Media, the texts of those
//! Media, and the TV Show Episodes around a video.

use std::time::Duration;

use anyhow::Context;
use sqlx::types::Json;
use sqlx_otel::QueryAnnotateExt;

use super::versions::{HeldPart, Video};
use crate::{
    db::{Pool, Transaction},
    domain::{
        accounts::preferences::Locale,
        contents::{ContentId, ExternalContentId, Image, MediaId},
        library::media_files::MediaFileId,
    },
};

/// A Media with its Content, in one Locale.
pub(super) struct MediaRow {
    pub(super) media_id: MediaId,
    pub(super) media_title: Option<String>,
    pub(super) group_number: Option<i32>,
    pub(super) number_in_group: Option<i32>,
    pub(super) content_id: ContentId,
    pub(super) external_content_id: ExternalContentId,
    pub(super) content_title: String,
    /// The Media's picture, else its Content's backdrop
    pub(super) image: Option<Image>,
}

/// The TV Show Episodes around those that a video holds.
#[derive(Default)]
pub(super) struct EpisodesAround {
    /// The last one in the Library before them
    pub(super) previous: Option<MediaId>,
    /// The first one after them, released or in the Library
    pub(super) next: Option<MediaId>,
}

/// Starts the transaction that several reads share, so that they all see the same database: an
/// import could otherwise add a Media File between them, and the videos would disagree with the
/// Episodes around.
pub(super) async fn begin_snapshot(db: &Pool) -> anyhow::Result<Transaction> {
    let mut transaction = db.begin().await.context("failed to start a transaction")?;
    sqlx::query!("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .with_operation("SET", "transaction")
        .execute(&mut transaction)
        .await
        .context("failed to take a snapshot of what the Player plays")?;
    Ok(transaction)
}

/// Returns the Media with these IDs, with their Content, in the Locale and in watching order.
pub(super) async fn read_media(
    transaction: &mut Transaction,
    media_ids: &[MediaId],
    locale: Locale,
) -> anyhow::Result<Vec<MediaRow>> {
    sqlx::query!(
        r#"
        SELECT m.id AS media_id, ml.title AS "media_title?", m.group_number, m.number_in_group,
            c.id AS content_id, c.content_type, c.main_external_id,
            coalesce(cl.title, c.original_title) AS "content_title!",
            coalesce(m.image, c.backdrop) AS "image: Json<Image>"
        FROM media m
        JOIN media_in_watching_order o ON o.media_id = m.id
        JOIN contents c ON c.id = m.content_id
        -- A Media or a Content whose texts a refresh didn't save in the Locale still plays
        LEFT JOIN media_localizations ml ON ml.media_id = m.id AND ml.locale = $2
        LEFT JOIN content_localizations cl ON cl.content_id = c.id AND cl.locale = $2
        WHERE m.id = ANY($1)
        ORDER BY o.watching_order
        "#,
        media_ids as &[MediaId],
        locale as Locale,
    )
    .with_operation("SELECT", "media")
    .fetch_all(&mut *transaction)
    .await
    .context("failed to read the Media to play")?
    .into_iter()
    .map(|row| {
        Ok(MediaRow {
            media_id: row.media_id,
            media_title: row.media_title,
            group_number: row.group_number,
            number_in_group: row.number_in_group,
            content_id: row.content_id,
            external_content_id: ExternalContentId::from_saved(
                row.content_type,
                &row.main_external_id,
            )?,
            content_title: row.content_title,
            image: row.image.map(|Json(image)| image),
        })
    })
    .collect()
}

/// Returns the videos that hold a Part of these Media, the oldest first: none for a Book, whose
/// files aren't videos.
pub(super) async fn read_videos_of_media(
    transaction: &mut Transaction,
    media_ids: &[MediaId],
) -> anyhow::Result<Vec<Video>> {
    let rows = sqlx::query!(
        r#"
        WITH holding AS (
            SELECT DISTINCT fp.media_file_id AS id
            FROM media_parts p
            JOIN media_file_parts fp ON fp.media_part_id = p.id
            WHERE p.media_id = ANY($1)
        )
        SELECT f.id AS "media_file_id: MediaFileId",
            extract(epoch FROM f.duration)::float8 AS "duration_seconds!",
            p.media_id, p.number, p.name,
            NOT EXISTS (
                SELECT
                FROM media_parts other
                JOIN media_file_parts ofp ON ofp.media_part_id = other.id
                WHERE other.media_id = p.media_id
                    AND NOT EXISTS (
                        SELECT
                        FROM media_file_parts same
                        WHERE same.media_file_id = f.id AND same.media_part_id = other.id
                    )
            ) AS "is_of_whole_media!"
        FROM holding
        JOIN media_files f ON f.id = holding.id
        JOIN media_file_parts fp ON fp.media_file_id = f.id
        JOIN media_parts p ON p.id = fp.media_part_id
        JOIN media_in_watching_order o ON o.media_id = p.media_id
        WHERE f.duration IS NOT NULL
        ORDER BY f.id, o.watching_order, p.number
        "#,
        media_ids as &[MediaId],
    )
    .with_operation("SELECT", "media_files")
    .fetch_all(&mut *transaction)
    .await
    .context("failed to read the videos of Media")?;

    let mut videos: Vec<Video> = Vec::new();
    for row in rows {
        let part = HeldPart {
            media_id: row.media_id,
            number: row.number,
            name: row.name,
            is_of_whole_media: row.is_of_whole_media,
        };
        match videos.last_mut() {
            Some(video) if video.id == row.media_file_id => video.parts.push(part),
            _ => videos.push(Video {
                id: row.media_file_id,
                duration: Duration::try_from_secs_f64(row.duration_seconds)
                    .context("a Media File's duration doesn't fit a Duration")?,
                parts: vec![part],
            }),
        }
    }
    Ok(videos)
}

/// Returns the Media that the Media File holds Parts of, such as both Episodes of a file of two:
/// none when there's no such file, or when it's Unmatched.
pub(super) async fn read_media_in_file(
    transaction: &mut Transaction,
    media_file_id: MediaFileId,
) -> anyhow::Result<Vec<MediaId>> {
    sqlx::query_scalar!(
        r#"
        SELECT DISTINCT p.media_id
        FROM media_file_parts fp
        JOIN media_parts p ON p.id = fp.media_part_id
        WHERE fp.media_file_id = $1
        "#,
        media_file_id as MediaFileId,
    )
    .with_operation("SELECT", "media_file_parts")
    .fetch_all(&mut *transaction)
    .await
    .context("failed to read the Media in a Media File")
}

/// Returns the TV Show Episodes around these Media: the last one before them in the Library, and the
/// first one after them, released or in the Library. The next one can be missing from the Library, as
/// the Player never skips it, but not when it isn't released either. Both are None for a Movie or a
/// Sports Event.
pub(super) async fn read_episodes_around(
    transaction: &mut Transaction,
    media_ids: &[MediaId],
) -> anyhow::Result<EpisodesAround> {
    let row = sqlx::query!(
        r#"
        WITH playing AS (
            SELECT m.content_id, min(o.watching_order) AS first, max(o.watching_order) AS last
            FROM media m
            JOIN media_in_watching_order o ON o.media_id = m.id
            WHERE m.id = ANY($1) AND m.media_type = 'tv_show_episode'
            GROUP BY m.content_id
        )
        SELECT (
                SELECT i.media_id
                FROM media_in_library i
                WHERE i.content_id = playing.content_id AND i.watching_order < playing.first
                ORDER BY i.watching_order DESC
                LIMIT 1
            ) AS "previous: MediaId",
            (
                SELECT o.media_id
                FROM media_in_watching_order o
                JOIN media_releases r ON r.media_id = o.media_id
                WHERE o.content_id = playing.content_id AND o.watching_order > playing.last
                    AND (
                        r.is_released
                        OR EXISTS (SELECT FROM media_in_library i WHERE i.media_id = o.media_id)
                    )
                ORDER BY o.watching_order
                LIMIT 1
            ) AS "next: MediaId"
        FROM playing
        "#,
        media_ids as &[MediaId],
    )
    .with_operation("SELECT", "media")
    .fetch_optional(&mut *transaction)
    .await
    .context("failed to read the TV Show Episodes around a video")?;

    // No row for a Movie or a Sports Event, which no Episode follows
    Ok(
        row.map_or_else(EpisodesAround::default, |row| EpisodesAround {
            previous: row.previous,
            next: row.next,
        }),
    )
}
