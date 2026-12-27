//! What the database keeps of the search for Markers: the version of each file searched, the season
//! it was compared with, and the Markers found.

use std::time::Duration;

use anyhow::Context;
use sqlx_otel::QueryAnnotateExt;

use super::{Marker, MarkerKind, MarkerSource, VideoFindings};
use crate::{
    db::{AnnotatedExecutor, Pool, Transaction},
    domain::{
        contents::{ContentId, MediaId},
        library::media_files::{MediaFileId, VideoVersion},
        playback::RETRY_UNREADABLE_AFTER,
    },
};

/// A season of a TV Show, whose Episodes share their Intro and their Credits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Season {
    pub(super) content_id: ContentId,
    /// 0 for the specials
    pub(super) number: i32,
}

/// A video of a Movie or of TV Show Episodes, with its search.
#[derive(Debug)]
pub(super) struct LibraryVideo {
    pub(super) version: VideoVersion,
    /// The one of its first Episode, or None for a Movie
    pub(super) season: Option<Season>,
    /// None until this version of its file is searched, and once a search that couldn't read it is
    /// over a day old
    pub(super) search: Option<CurrentSearch>,
}

/// A search that still counts, so its video isn't searched again.
#[derive(Debug)]
pub(super) struct CurrentSearch {
    /// The one it was last compared in
    pub(super) compared_season: Option<Season>,
}

/// A video of a season's TV Show Episodes whose file didn't change since its search.
#[derive(Debug)]
pub(super) struct SearchedEpisode {
    pub(super) version: VideoVersion,
    pub(super) duration: Duration,
    /// Those it holds a Part of
    pub(super) media_ids: Vec<MediaId>,
    pub(super) has_fingerprints: bool,
    /// Whether it wasn't compared with this season since its search
    pub(super) needs_comparison: bool,
    /// The kinds of the Markers its chapters gave
    pub(super) chapter_kinds: Vec<MarkerKind>,
}

/// Returns the videos of the Movies and TV Show Episodes in the Library, in the order of their first
/// Part, which sorts those of one season.
pub(super) async fn list_videos(db: &Pool) -> anyhow::Result<Vec<LibraryVideo>> {
    let rows = sqlx::query!(
        r#"
        -- A file across two seasons is in the one of its first Part
        WITH first_parts AS (
            SELECT DISTINCT ON (fp.media_file_id) fp.media_file_id, m.content_id, m.group_number,
                m.number_in_group, p.number
            FROM media_file_parts fp
            JOIN media_parts p ON p.id = fp.media_part_id
            JOIN media m ON m.id = p.media_id
            JOIN media_in_watching_order o ON o.media_id = m.id
            WHERE m.media_type IN ('movie', 'tv_show_episode')
            ORDER BY fp.media_file_id, o.watching_order, p.number
        )
        SELECT f.id AS "media_file_id: MediaFileId", f.size, f.modified_at,
            first.content_id, first.group_number AS season_number,
            s.media_file_id IS NOT NULL AS "is_searched!",
            s.compared_content_id AS "compared_content_id?: ContentId",
            s.compared_season AS "compared_season?"
        FROM first_parts first
        JOIN media_files f ON f.id = first.media_file_id
        LEFT JOIN marker_searches s
            ON s.media_file_id = f.id AND s.size = f.size AND s.modified_at = f.modified_at
            AND (s.unreadable_at IS NULL OR s.unreadable_at >= now() - make_interval(secs => $1))
        WHERE f.duration IS NOT NULL
        ORDER BY first.number_in_group, first.number, f.id
        "#,
        RETRY_UNREADABLE_AFTER.as_secs_f64(),
    )
    .with_operation("SELECT", "media_files")
    .fetch_all(db)
    .await
    .context("failed to list the videos to search for Markers")?;

    let videos = rows.into_iter().map(|row| {
        let compared_season = row
            .compared_content_id
            .zip(row.compared_season)
            .map(|(content_id, number)| Season { content_id, number });
        LibraryVideo {
            version: VideoVersion {
                media_file_id: row.media_file_id,
                size: row.size,
                modified_at: row.modified_at.to_jiff(),
            },
            season: row.season_number.map(|number| Season {
                content_id: row.content_id,
                number,
            }),
            search: row.is_searched.then_some(CurrentSearch { compared_season }),
        }
    });
    Ok(videos.collect())
}

/// Returns the videos of the season whose file didn't change since their search, in the order of their
/// first Part. A video across two seasons is in the one of its first Part.
pub(super) async fn list_season_episodes(
    db: &Pool,
    season: Season,
) -> anyhow::Result<Vec<SearchedEpisode>> {
    let rows = sqlx::query!(
        r#"
        WITH held_parts AS (
            SELECT fp.media_file_id, p.media_id, m.group_number, m.number_in_group, p.number,
                o.watching_order
            FROM media m
            JOIN media_in_watching_order o ON o.media_id = m.id
            JOIN media_parts p ON p.media_id = m.id
            JOIN media_file_parts fp ON fp.media_part_id = p.id
            WHERE m.content_id = $1 AND m.media_type = 'tv_show_episode'
        ),
        first_parts AS (
            SELECT DISTINCT ON (media_file_id) media_file_id, group_number, number_in_group, number
            FROM held_parts
            ORDER BY media_file_id, watching_order, number
        ),
        held_media AS (
            SELECT media_file_id, array_agg(DISTINCT media_id) AS media_ids
            FROM held_parts
            GROUP BY media_file_id
        ),
        chapter_markers AS (
            SELECT k.media_file_id, array_agg(k.kind) AS kinds
            FROM first_parts first
            JOIN markers k ON k.media_file_id = first.media_file_id
            WHERE first.group_number = $2 AND k.source = 'chapter'
            GROUP BY k.media_file_id
        )
        SELECT f.id AS "media_file_id: MediaFileId", f.size, f.modified_at,
            extract(epoch FROM f.duration)::float8 AS "duration_seconds!",
            held.media_ids AS "media_ids!: Vec<MediaId>",
            s.has_fingerprints,
            (s.compared_content_id, s.compared_season) IS DISTINCT FROM ($1, $2)
                AS "needs_comparison!",
            coalesce(c.kinds, '{}') AS "chapter_kinds!: Vec<MarkerKind>"
        FROM first_parts first
        JOIN held_media held ON held.media_file_id = first.media_file_id
        JOIN media_files f ON f.id = first.media_file_id
        JOIN marker_searches s
            ON s.media_file_id = f.id AND s.size = f.size AND s.modified_at = f.modified_at
        LEFT JOIN chapter_markers c ON c.media_file_id = f.id
        WHERE first.group_number = $2 AND f.duration IS NOT NULL
        ORDER BY first.number_in_group, first.number, f.id
        "#,
        season.content_id as ContentId,
        season.number,
    )
    .with_operation("SELECT", "marker_searches")
    .fetch_all(db)
    .await
    .context("failed to list the searched Episodes of a season")?;

    rows.into_iter()
        .map(|row| {
            Ok(SearchedEpisode {
                version: VideoVersion {
                    media_file_id: row.media_file_id,
                    size: row.size,
                    modified_at: row.modified_at.to_jiff(),
                },
                duration: Duration::try_from_secs_f64(row.duration_seconds)
                    .context("a Media File's duration doesn't fit a Duration")?,
                media_ids: row.media_ids,
                has_fingerprints: row.has_fingerprints,
                needs_comparison: row.needs_comparison,
                chapter_kinds: row.chapter_kinds,
            })
        })
        .collect()
}

/// Returns the Media Files whose fingerprints the data folder keeps.
pub(super) async fn list_ids_with_fingerprints(db: &Pool) -> anyhow::Result<Vec<MediaFileId>> {
    sqlx::query_scalar!("SELECT media_file_id FROM marker_searches WHERE has_fingerprints")
        .with_operation("SELECT", "marker_searches")
        .fetch_all(db)
        .await
        .context("failed to list the Media Files with fingerprints")
}

/// Has the video wait another day before it's read again, and keeps all that its last search found.
/// Returns whether it did: not when this version of its file was never searched.
pub(super) async fn postpone_retry(db: &Pool, version: &VideoVersion) -> anyhow::Result<bool> {
    let postponed = sqlx::query!(
        r#"
        UPDATE marker_searches SET unreadable_at = now()
        WHERE media_file_id = $1 AND size = $2 AND modified_at = $3
        "#,
        version.media_file_id as MediaFileId,
        version.size,
        jiff_sqlx::Timestamp::from(version.modified_at),
    )
    .with_operation("UPDATE", "marker_searches")
    .execute(db)
    .await
    .context("failed to postpone the next search of an unreadable video")?;
    Ok(postponed.rows_affected() > 0)
}

/// Saves that this version of the video was searched, with the Markers of its chapters, in place of
/// what the last search found: its season then has to be compared again. An unreadable video is
/// searched again after a day. Returns whether it did: not when the file changed or was deleted
/// meanwhile.
pub(super) async fn save_search(
    db: &Pool,
    version: &VideoVersion,
    findings: &VideoFindings,
) -> anyhow::Result<bool> {
    let mut transaction = db.begin().await.context("failed to start a transaction")?;
    let saved = sqlx::query!(
        r#"
        INSERT INTO marker_searches
            (media_file_id, size, modified_at, has_fingerprints, unreadable_at)
        SELECT id, size, modified_at, $4, CASE WHEN $5 THEN now() END
        FROM media_files
        WHERE id = $1 AND size = $2 AND modified_at = $3
        FOR KEY SHARE
        ON CONFLICT (media_file_id) DO UPDATE
        SET size = excluded.size, modified_at = excluded.modified_at,
            has_fingerprints = excluded.has_fingerprints, unreadable_at = excluded.unreadable_at,
            compared_content_id = NULL, compared_season = NULL
        "#,
        version.media_file_id as MediaFileId,
        version.size,
        jiff_sqlx::Timestamp::from(version.modified_at),
        findings.fingerprints.is_some(),
        findings.is_unreadable,
    )
    .with_operation("INSERT", "marker_searches")
    .execute(&mut transaction)
    .await
    .context("failed to save a search for Markers")?;
    if saved.rows_affected() == 0 {
        return Ok(false);
    }

    sqlx::query!(
        "DELETE FROM markers WHERE media_file_id = $1",
        version.media_file_id as MediaFileId,
    )
    .with_operation("DELETE", "markers")
    .execute(&mut transaction)
    .await
    .context("failed to delete the Markers of the last search")?;
    insert_markers(
        &mut transaction,
        version.media_file_id,
        MarkerSource::Chapter,
        &findings.chapter_markers,
    )
    .await?;
    transaction
        .commit()
        .await
        .context("failed to save the Markers of a video's chapters")?;
    Ok(true)
}

/// Saves that this version of the video was compared with its season, with the Markers they share, in
/// place of those of the last comparison. Those of its chapters stay. Returns whether it did: not when
/// the file was searched again or deleted meanwhile.
pub(super) async fn save_comparison(
    db: &Pool,
    version: &VideoVersion,
    season: Season,
    audio_markers: &[Marker],
) -> anyhow::Result<bool> {
    let mut transaction = db.begin().await.context("failed to start a transaction")?;
    let saved = sqlx::query!(
        r#"
        UPDATE marker_searches
        SET compared_content_id = $4, compared_season = $5
        WHERE media_file_id = $1 AND size = $2 AND modified_at = $3
        "#,
        version.media_file_id as MediaFileId,
        version.size,
        jiff_sqlx::Timestamp::from(version.modified_at),
        season.content_id as ContentId,
        season.number,
    )
    .with_operation("UPDATE", "marker_searches")
    .execute(&mut transaction)
    .await
    .context("failed to save the comparison of a season")?;
    if saved.rows_affected() == 0 {
        return Ok(false);
    }

    sqlx::query!(
        "DELETE FROM markers WHERE media_file_id = $1 AND source = 'audio'",
        version.media_file_id as MediaFileId,
    )
    .with_operation("DELETE", "markers")
    .execute(&mut transaction)
    .await
    .context("failed to delete the Markers of the last comparison")?;
    insert_markers(
        &mut transaction,
        version.media_file_id,
        MarkerSource::Audio,
        audio_markers,
    )
    .await?;
    transaction
        .commit()
        .await
        .context("failed to save the Markers a season shares")?;
    Ok(true)
}

/// Saves that the audio of this version of the video can't be read, though it once was: the video is
/// searched again after a day.
pub(super) async fn forget_fingerprints(db: &Pool, version: &VideoVersion) -> anyhow::Result<()> {
    sqlx::query!(
        r#"
        UPDATE marker_searches SET has_fingerprints = false, unreadable_at = now()
        WHERE media_file_id = $1 AND size = $2 AND modified_at = $3
        "#,
        version.media_file_id as MediaFileId,
        version.size,
        jiff_sqlx::Timestamp::from(version.modified_at),
    )
    .with_operation("UPDATE", "marker_searches")
    .execute(db)
    .await
    .context("failed to save that a video's audio can't be read")?;
    Ok(())
}

/// Returns the Media File's Markers, by start, then by end: none until its file, as it is now, was
/// searched.
///
/// Not an `async fn`, for the same reason as `playback::store::read_video`.
// TODO: make it one once https://github.com/rust-lang/rust/issues/110338 is fixed
pub(in crate::domain::playback) fn read_markers<'a>(
    db: impl AnnotatedExecutor<'a> + 'a,
    media_file_id: MediaFileId,
) -> impl Future<Output = anyhow::Result<Vec<Marker>>> + Send + 'a {
    let reading_rows = sqlx::query!(
        r#"
        SELECT m.kind, m.start_seconds, m.end_seconds
        FROM markers m
        JOIN marker_searches s ON s.media_file_id = m.media_file_id
        JOIN media_files f
            ON f.id = s.media_file_id AND f.size = s.size AND f.modified_at = s.modified_at
        WHERE m.media_file_id = $1
        ORDER BY m.start_seconds, m.end_seconds, m.kind
        "#,
        media_file_id as MediaFileId,
    )
    .fetch_all(db.with_operation("SELECT", "markers"));

    async move {
        let rows = reading_rows
            .await
            .context("failed to read a Media File's Markers")?;
        rows.into_iter()
            .map(|row| {
                let time = |seconds| {
                    Duration::try_from_secs_f64(seconds)
                        .context("a Marker's time doesn't fit a Duration")
                };
                Ok(Marker {
                    kind: row.kind,
                    start: time(row.start_seconds)?,
                    end: time(row.end_seconds)?,
                })
            })
            .collect()
    }
}

/// Inserts the Markers, except of the kinds that the Media File already has.
async fn insert_markers(
    transaction: &mut Transaction,
    media_file_id: MediaFileId,
    source: MarkerSource,
    markers: &[Marker],
) -> anyhow::Result<()> {
    if markers.is_empty() {
        return Ok(());
    }

    let kinds: Vec<MarkerKind> = markers.iter().map(|marker| marker.kind).collect();
    let starts: Vec<f64> = markers.iter().map(|it| it.start.as_secs_f64()).collect();
    let ends: Vec<f64> = markers.iter().map(|it| it.end.as_secs_f64()).collect();
    sqlx::query!(
        r#"
        INSERT INTO markers (media_file_id, source, kind, start_seconds, end_seconds)
        SELECT $1, $2, *
        FROM unnest($3::marker_kind[], $4::double precision[], $5::double precision[])
        ON CONFLICT (media_file_id, kind) DO NOTHING
        "#,
        media_file_id as MediaFileId,
        source as MarkerSource,
        &kinds as &[MarkerKind],
        &starts,
        &ends,
    )
    .with_operation("INSERT", "markers")
    .execute(&mut *transaction)
    .await
    .context("failed to save Markers")?;
    Ok(())
}
