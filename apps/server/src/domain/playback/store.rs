//! What the database says of what plays: the videos that hold Parts of Media, the texts of those
//! Media, and the TV Show Episodes around a video.

use std::time::Duration;

use anyhow::Context;
use sqlx::types::Json;
use sqlx_otel::QueryAnnotateExt;

use super::versions::{HeldPart, Video};
use crate::{
    db::{AnnotatedExecutor, Pool, Transaction},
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

/// A Part that a video holds, with the video.
struct HeldPartRow {
    media_file_id: MediaFileId,
    duration_seconds: f64,
    media_id: MediaId,
    number: i32,
    name: Option<String>,
    is_of_whole_media: bool,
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

/// Returns the video with every Part it holds, or None when there's no such video, or when it's
/// Unmatched.
///
/// Not an `async fn`, as `read_videos_by_id`.
pub(super) fn read_video<'a>(
    db: impl AnnotatedExecutor<'a> + 'a,
    media_file_id: MediaFileId,
) -> impl Future<Output = anyhow::Result<Option<Video>>> + Send + 'a {
    let reading_videos = read_videos_by_id(db, &[media_file_id]);
    async move { Ok(reading_videos.await?.pop()) }
}

/// Returns the videos with these IDs, each with every Part it holds, leaving out those that are gone
/// or Unmatched. A single statement, as each viewer's Player saves a position every 10 seconds.
///
/// Not an `async fn`: the compiler then fails to prove that its callers' futures are `Send`, as routes
/// need them.
// TODO: make it one once https://github.com/rust-lang/rust/issues/110338 is fixed
pub(super) fn read_videos_by_id<'a, E: AnnotatedExecutor<'a> + 'a>(
    db: E,
    media_file_ids: &[MediaFileId],
) -> impl Future<Output = anyhow::Result<Vec<Video>>> + Send + use<'a, E> {
    let reading_rows = sqlx::query_as!(
        HeldPartRow,
        r#"
        WITH held AS (
            SELECT fp.media_file_id, p.media_id, p.number, p.name,
                count(*) OVER (PARTITION BY fp.media_file_id, p.media_id) AS count
            FROM media_file_parts fp
            JOIN media_parts p ON p.id = fp.media_part_id
            WHERE fp.media_file_id = ANY($1)
        ),
        in_library AS (
            SELECT p.media_id, count(DISTINCT p.id) AS count
            FROM media_parts p
            JOIN media_file_parts fp ON fp.media_part_id = p.id
            WHERE p.media_id IN (SELECT media_id FROM held)
            GROUP BY p.media_id
        )
        SELECT f.id AS "media_file_id: MediaFileId",
            extract(epoch FROM f.duration)::float8 AS "duration_seconds!",
            held.media_id, held.number, held.name,
            held.count = in_library.count AS "is_of_whole_media!"
        FROM held
        JOIN in_library ON in_library.media_id = held.media_id
        JOIN media_files f ON f.id = held.media_file_id
        JOIN media_in_watching_order o ON o.media_id = held.media_id
        WHERE f.duration IS NOT NULL
        ORDER BY f.id, o.watching_order, held.number
        "#,
        media_file_ids as &[MediaFileId],
    )
    .fetch_all(db.with_operation("SELECT", "media_files"));

    async move {
        let rows = reading_rows.await.context("failed to read videos by ID")?;
        videos_from_rows(rows)
    }
}

/// Returns the videos that hold a Part of these Media, the oldest first, each with every Part it
/// holds: none for a Book, whose files aren't videos.
pub(super) async fn read_videos_of_media(
    transaction: &mut Transaction,
    media_ids: &[MediaId],
) -> anyhow::Result<Vec<Video>> {
    let rows = sqlx::query_as!(
        HeldPartRow,
        r#"
        WITH holding AS (
            SELECT DISTINCT fp.media_file_id AS id
            FROM media_parts p
            JOIN media_file_parts fp ON fp.media_part_id = p.id
            WHERE p.media_id = ANY($1)
        ),
        held AS (
            SELECT fp.media_file_id, p.media_id, p.number, p.name,
                count(*) OVER (PARTITION BY fp.media_file_id, p.media_id) AS count
            FROM holding
            JOIN media_file_parts fp ON fp.media_file_id = holding.id
            JOIN media_parts p ON p.id = fp.media_part_id
        ),
        in_library AS (
            SELECT p.media_id, count(DISTINCT p.id) AS count
            FROM media_parts p
            JOIN media_file_parts fp ON fp.media_part_id = p.id
            WHERE p.media_id IN (SELECT media_id FROM held)
            GROUP BY p.media_id
        )
        SELECT f.id AS "media_file_id: MediaFileId",
            extract(epoch FROM f.duration)::float8 AS "duration_seconds!",
            held.media_id, held.number, held.name,
            held.count = in_library.count AS "is_of_whole_media!"
        FROM held
        JOIN in_library ON in_library.media_id = held.media_id
        JOIN media_files f ON f.id = held.media_file_id
        JOIN media_in_watching_order o ON o.media_id = held.media_id
        WHERE f.duration IS NOT NULL
        ORDER BY f.id, o.watching_order, held.number
        "#,
        media_ids as &[MediaId],
    )
    .with_operation("SELECT", "media_files")
    .fetch_all(&mut *transaction)
    .await
    .context("failed to read the videos of Media")?;
    videos_from_rows(rows)
}

/// Returns the videos whose Parts the rows are, which come sorted by video.
fn videos_from_rows(rows: Vec<HeldPartRow>) -> anyhow::Result<Vec<Video>> {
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

/// Returns the Media that the video holds Parts of, such as both Episodes of a file of two: none
/// when there's no such video, or when it's Unmatched.
pub(super) async fn read_media_in_video(
    transaction: &mut Transaction,
    media_file_id: MediaFileId,
) -> anyhow::Result<Vec<MediaId>> {
    sqlx::query_scalar!(
        r#"
        SELECT DISTINCT p.media_id
        FROM media_files f
        JOIN media_file_parts fp ON fp.media_file_id = f.id
        JOIN media_parts p ON p.id = fp.media_part_id
        WHERE f.id = $1 AND f.duration IS NOT NULL
        "#,
        media_file_id as MediaFileId,
    )
    .with_operation("SELECT", "media_file_parts")
    .fetch_all(&mut *transaction)
    .await
    .context("failed to read the Media in a video")
}

/// Returns the last TV Show Episode before these Media in the Library, or None before the first, and
/// for a Movie or a Sports Event.
pub(super) async fn read_previous_episode(
    transaction: &mut Transaction,
    media_ids: &[MediaId],
) -> anyhow::Result<Option<MediaId>> {
    sqlx::query_scalar!(
        r#"
        WITH playing AS (
            SELECT m.content_id, min(o.watching_order) AS first
            FROM media m
            JOIN media_in_watching_order o ON o.media_id = m.id
            WHERE m.id = ANY($1) AND m.media_type = 'tv_show_episode'
            GROUP BY m.content_id
        )
        SELECT i.media_id AS "media_id!: MediaId"
        FROM playing
        JOIN media_in_library i ON i.content_id = playing.content_id
        WHERE i.watching_order < playing.first
        ORDER BY i.watching_order DESC
        LIMIT 1
        "#,
        media_ids as &[MediaId],
    )
    .with_operation("SELECT", "media")
    .fetch_optional(&mut *transaction)
    .await
    .context("failed to read the TV Show Episode before a video")
}

/// Returns the first TV Show Episode after these Media, released or in the Library, or None after the
/// last, and for a Movie or a Sports Event. It can be missing from the Library, as the Player never
/// skips it, but not when it isn't released either.
pub(super) async fn read_next_episode(
    transaction: &mut Transaction,
    media_ids: &[MediaId],
) -> anyhow::Result<Option<MediaId>> {
    sqlx::query_scalar!(
        r#"
        WITH playing AS (
            SELECT m.content_id, max(o.watching_order) AS last
            FROM media m
            JOIN media_in_watching_order o ON o.media_id = m.id
            WHERE m.id = ANY($1) AND m.media_type = 'tv_show_episode'
            GROUP BY m.content_id
        ),
        later AS (
            SELECT o.media_id, o.watching_order, r.is_released
            FROM playing
            JOIN media_in_watching_order o ON o.content_id = playing.content_id
            JOIN media_releases r ON r.media_id = o.media_id
            WHERE o.watching_order > playing.last
        ),
        -- Read apart: Postgres would look an Episode up among the whole Library's otherwise
        unreleased_in_library AS (
            SELECT later.media_id
            FROM later
            JOIN media_in_library i ON i.media_id = later.media_id
            WHERE NOT later.is_released
        )
        SELECT media_id AS "media_id!: MediaId"
        FROM later
        WHERE is_released OR media_id IN (SELECT media_id FROM unreleased_in_library)
        ORDER BY watching_order
        LIMIT 1
        "#,
        media_ids as &[MediaId],
    )
    .with_operation("SELECT", "media")
    .fetch_optional(&mut *transaction)
    .await
    .context("failed to read the TV Show Episode after a video")
}
