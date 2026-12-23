//! What the database says of what the Player plays: the Media a Media File holds Parts of, the
//! Parts its Media Files hold, and the TV Show Episodes around it.

use std::time::Duration;

use anyhow::Context;
use sqlx::types::Json;
use sqlx_otel::QueryAnnotateExt;

use super::PlaybackEpisode;
use crate::{
    db::{Pool, Transaction},
    domain::{
        accounts::preferences::Locale,
        contents::{ContentId, ExternalContentId, Image, MediaId},
        library::media_files::MediaFileId,
    },
};

/// The Media the Player plays, with its Content, in one Locale.
pub(super) struct MediaRow {
    pub(super) media_id: MediaId,
    pub(super) media_title: Option<String>,
    pub(super) group_number: Option<i32>,
    pub(super) number_in_group: Option<i32>,
    pub(super) content_id: ContentId,
    pub(super) external_content_id: ExternalContentId,
    pub(super) content_title: String,
    pub(super) image: Option<Image>,
}

/// A Part of a Media that one of its videos holds.
pub(super) struct HeldPart {
    pub(super) media_id: MediaId,
    pub(super) media_file_id: MediaFileId,
    /// How long the whole video plays
    pub(super) duration: Duration,
    pub(super) part_number: i32,
    pub(super) part_name: Option<String>,
}

/// A `HeldPart`, as the queries read it.
struct HeldPartRow {
    media_id: MediaId,
    media_file_id: MediaFileId,
    duration_seconds: f64,
    part_number: i32,
    part_name: Option<String>,
}

impl TryFrom<HeldPartRow> for HeldPart {
    type Error = anyhow::Error;

    fn try_from(row: HeldPartRow) -> anyhow::Result<Self> {
        Ok(Self {
            media_id: row.media_id,
            media_file_id: row.media_file_id,
            duration: Duration::try_from_secs_f64(row.duration_seconds)
                .context("a Media File's duration doesn't fit a Duration")?,
            part_number: row.part_number,
            part_name: row.part_name,
        })
    }
}

/// The TV Show Episodes the Player moves to from the one it plays.
#[derive(Default)]
pub(super) struct EpisodesAround {
    /// The Episode in the Library before it, which Previous goes to
    pub(super) previous: Option<PlaybackEpisode>,
    /// The next Episode, released or in the Library, that its Media Files don't hold: Next and the
    /// end of its last file go to it
    pub(super) next: Option<PlaybackEpisode>,
}

/// Starts the transaction that several reads share, so that they all see the same database: an
/// import could otherwise add a Media File between them, and the Episodes around would disagree
/// with the files playing.
pub(super) async fn begin_snapshot(db: &Pool) -> anyhow::Result<Transaction> {
    let mut transaction = db.begin().await.context("failed to start a transaction")?;
    sqlx::query!("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .with_operation("SET", "transaction")
        .execute(&mut transaction)
        .await
        .context("failed to take a snapshot of what the Player plays")?;
    Ok(transaction)
}

/// Returns the Media in the Library with this ID, with its Content, in the Locale, or None when
/// there's no such Media or no Media File holds one of its Parts.
pub(super) async fn read_media(
    transaction: &mut Transaction,
    media_id: MediaId,
    locale: Locale,
) -> anyhow::Result<Option<MediaRow>> {
    let row = sqlx::query!(
        r#"
        SELECT m.id AS "media_id: MediaId", ml.title AS media_title, m.group_number,
            m.number_in_group, c.id AS "content_id: ContentId", c.content_type,
            c.main_external_id,
            coalesce(cl.title, c.original_title) AS "content_title!",
            coalesce(m.image, c.backdrop) AS "image: Json<Image>"
        FROM media_in_library i
        JOIN media m ON m.id = i.media_id
        JOIN contents c ON c.id = m.content_id
        -- A Media or a Content whose texts a refresh didn't save in the Locale still plays
        LEFT JOIN media_localizations ml ON ml.media_id = m.id AND ml.locale = $2
        LEFT JOIN content_localizations cl ON cl.content_id = c.id AND cl.locale = $2
        WHERE i.media_id = $1
        "#,
        media_id as MediaId,
        locale as Locale,
    )
    .with_operation("SELECT", "media_in_library")
    .fetch_optional(&mut *transaction)
    .await
    .context("failed to read the Media to play")?;

    let Some(row) = row else {
        return Ok(None);
    };
    let external_content_id =
        ExternalContentId::from_saved(row.content_type, &row.main_external_id)?;
    Ok(Some(MediaRow {
        media_id: row.media_id,
        media_title: row.media_title,
        group_number: row.group_number,
        number_in_group: row.number_in_group,
        content_id: row.content_id,
        external_content_id,
        content_title: row.content_title,
        image: row.image.map(|Json(image)| image),
    }))
}

/// Returns the Parts of the Media that its videos hold: none for a Book, whose files aren't videos.
pub(super) async fn read_held_parts(
    transaction: &mut Transaction,
    media_id: MediaId,
) -> anyhow::Result<Vec<HeldPart>> {
    sqlx::query_as!(
        HeldPartRow,
        r#"
        SELECT p.media_id, f.id AS "media_file_id: MediaFileId",
            extract(epoch FROM f.duration)::float8 AS "duration_seconds!",
            p.number AS part_number, p.name AS part_name
        FROM media_parts p
        JOIN media_file_parts fp ON fp.media_part_id = p.id
        JOIN media_files f ON f.id = fp.media_file_id
        WHERE p.media_id = $1 AND f.duration IS NOT NULL
        "#,
        media_id as MediaId,
    )
    .with_operation("SELECT", "media_parts")
    .fetch_all(&mut *transaction)
    .await
    .context("failed to read the Media Files to play")?
    .into_iter()
    .map(HeldPart::try_from)
    .collect()
}

/// Returns the Parts that videos hold of each Media in this video, such as both Episodes of a file
/// of two: none when there's no such video, or when it's Unmatched.
///
/// It's a single statement, as each viewer's Player runs it every 10 seconds.
pub(super) async fn read_held_parts_of_media_in_file(
    db: &Pool,
    media_file_id: MediaFileId,
) -> anyhow::Result<Vec<HeldPart>> {
    sqlx::query_as!(
        HeldPartRow,
        r#"
        WITH media_in_file AS (
            SELECT DISTINCT p.media_id
            FROM media_files f
            JOIN media_file_parts fp ON fp.media_file_id = f.id
            JOIN media_parts p ON p.id = fp.media_part_id
            WHERE f.id = $1 AND f.duration IS NOT NULL
        )
        SELECT p.media_id, f.id AS "media_file_id: MediaFileId",
            extract(epoch FROM f.duration)::float8 AS "duration_seconds!",
            p.number AS part_number, p.name AS part_name
        FROM media_in_file
        JOIN media_parts p ON p.media_id = media_in_file.media_id
        JOIN media_file_parts fp ON fp.media_part_id = p.id
        JOIN media_files f ON f.id = fp.media_file_id
        WHERE f.duration IS NOT NULL
        "#,
        media_file_id as MediaFileId,
    )
    .with_operation("SELECT", "media_parts")
    .fetch_all(db)
    .await
    .context("failed to read the Media Files of the Media playing")?
    .into_iter()
    .map(HeldPart::try_from)
    .collect()
}

/// Returns the TV Show Episodes the Player moves to from the Media: the one before it in the
/// Library, and the next one that the Media Files playing don't hold, such as Episode 3 after a
/// file of Episodes 1 and 2. The next one can be missing from the Library, as the Player never
/// skips it, but not when it isn't released either. Both are None for a Movie or a Sports Event.
pub(super) async fn read_episodes_around(
    transaction: &mut Transaction,
    media_id: MediaId,
    media_file_ids_playing: &[MediaFileId],
) -> anyhow::Result<EpisodesAround> {
    let row = sqlx::query!(
        r#"
        WITH playing AS (
            SELECT content_id FROM media WHERE id = $1 AND media_type = 'tv_show_episode'
        ),
        episodes AS (
            SELECT m.id, m.group_number, m.number_in_group, r.is_released, o.watching_order,
                EXISTS (SELECT FROM media_in_library i WHERE i.media_id = m.id) AS is_in_library,
                EXISTS (
                    SELECT
                    FROM media_parts p
                    JOIN media_file_parts fp ON fp.media_part_id = p.id
                    WHERE p.media_id = m.id AND fp.media_file_id = ANY($2)
                ) AS is_in_the_files_playing
            FROM media m
            JOIN playing ON playing.content_id = m.content_id
            JOIN media_in_watching_order o ON o.media_id = m.id
            JOIN media_releases r ON r.media_id = m.id
            WHERE m.media_type = 'tv_show_episode'
        ),
        -- Previous goes back one Episode, whatever the files playing hold
        previous_episode AS (
            SELECT id, lag(id) OVER (ORDER BY watching_order) AS media_id
            FROM episodes
            WHERE is_in_library
        ),
        -- Next leaves out the Episodes the files playing hold: they're watched by then
        next_episode AS (
            SELECT id, lead(id) OVER (ORDER BY watching_order) AS media_id
            FROM episodes
            WHERE id = $1
                OR (
                    NOT is_in_the_files_playing
                    AND (is_in_library OR is_released)
                )
        )
        SELECT prev.id AS "previous_id?: MediaId",
            prev.group_number AS previous_group_number,
            prev.number_in_group AS previous_number_in_group,
            next.id AS "next_id?: MediaId",
            next.group_number AS next_group_number,
            next.number_in_group AS next_number_in_group,
            next.is_in_library AS "is_next_in_library?"
        FROM previous_episode
        JOIN next_episode ON next_episode.id = previous_episode.id
        LEFT JOIN episodes prev ON prev.id = previous_episode.media_id
        LEFT JOIN episodes next ON next.id = next_episode.media_id
        WHERE previous_episode.id = $1
        "#,
        media_id as MediaId,
        media_file_ids_playing as &[MediaFileId],
    )
    .with_operation("SELECT", "media")
    .fetch_optional(&mut *transaction)
    .await
    .context("failed to read the TV Show Episodes around the Media")?;

    // No row for a Movie or a Sports Event, which no Episode follows
    let Some(row) = row else {
        return Ok(EpisodesAround::default());
    };
    Ok(EpisodesAround {
        previous: row.previous_id.map(|id| PlaybackEpisode {
            id,
            group_number: row.previous_group_number,
            number_in_group: row.previous_number_in_group,
            is_in_library: true,
        }),
        next: row.next_id.map(|id| PlaybackEpisode {
            id,
            group_number: row.next_group_number,
            number_in_group: row.next_number_in_group,
            is_in_library: row.is_next_in_library == Some(true),
        }),
    })
}
