//! Watch Progress: what each User watched, where they stopped, what they watch next, and who watched
//! a Content.
//!
//! It's saved per Media, so a Content's is worked out when it's read. A TV Show's then follows the
//! Episodes that come out, without anything to update. What a User watches next only depends on
//! what they watched: when it isn't in the Library, `is_in_library` says so, and Play waits for it.
//!
//! `record` tells `activity_feed` of each Media a User finishes playing.
//!
//! `playback` calls `record` as a Media plays, `last_played` to resume it, and
//! `last_media_file_of_content` to suggest a Version: it knows the Media Files, and this domain what a
//! position in them means.

pub mod continue_watching;

use std::{collections::HashMap, time::Duration};

use anyhow::Context;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use sqlx::PgExecutor;
use sqlx_otel::QueryAnnotateExt;
use utoipa::ToSchema;

use crate::{
    AppContext,
    changes::{Audience, Change},
    db::{Pool, Transaction},
    domain::{
        accounts::users::{UserId, UserSummary},
        activity_feed,
        contents::{ContentId, MediaId},
        library::media_files::MediaFileId,
    },
};

/// How far into a Media a User gets before it counts: under that, they only tried it
const MIN_PERCENT_TO_COUNT: u8 = 10;

/// How far a User got in a Content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum WatchStatus {
    NotStarted,
    /// Started, but not Watched. A TV Show is once one of its Episodes is Watched or started, until
    /// all its released ones are Watched
    InProgress,
    Watched,
}

/// A User's progress in a Content, which its Play button and its poster show.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct ContentWatchProgress {
    pub status: WatchStatus,
    /// What the User watches next, or null for a Book, which they read, and for a TV Show without
    /// Episodes
    #[schema(required = true)]
    pub next_media: Option<NextMedia>,
    /// What its progress bar shows, from 0 to 100, or null without one: how far into a Movie or a
    /// Sports Event the User is, or the share of the released Episodes they watched, for a TV Show
    /// in progress
    #[schema(required = true)]
    pub percent: Option<u8>,
    /// Whether the User can mark all of it as watched: not a TV Show without a released Episode
    pub can_mark_watched: bool,
}

/// The Media of a Content that a User watches next.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct NextMedia {
    pub id: MediaId,
    /// A TV Show Episode's season
    #[schema(required = true)]
    pub group_number: Option<i32>,
    /// A TV Show Episode's number in its season
    #[schema(required = true)]
    pub number_in_group: Option<i32>,
    /// Whether Play can open it
    pub is_in_library: bool,
    /// Whether it has a position to resume from
    pub can_resume: bool,
}

/// A User's progress in a Media they started.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct MediaWatchProgress {
    /// Stays true while they play it again
    pub is_watched: bool,
    /// How far into it they are, from 0 to 100, or null without a position to resume from
    #[schema(required = true)]
    pub percent: Option<u8>,
}

/// A User who watched a Content, or is watching it, as every User sees them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct Watcher {
    pub user: UserSummary,
    /// Whether they finished it: for a TV Show, all its released Episodes
    pub is_watched: bool,
    /// When they last played or marked one of its Media
    #[schema(value_type = String, format = DateTime)]
    pub last_watched_at: Timestamp,
}

/// A User's progress in a Content, with what only Continue Watching needs, such as how far they are
/// in the Media they watch next.
struct ProgressWithNextMedia {
    progress: ContentWatchProgress,
    /// Whether they watched one of its Media, or are at least `MIN_PERCENT_TO_COUNT` into one
    has_media_to_continue_from: bool,
    /// None without a position to resume from
    next_media_percent: Option<u8>,
    /// None without a position to resume from
    next_media_seconds_left: Option<u32>,
}

/// How far a User is in a Media, as the Player reports it.
#[derive(Clone, Copy, Debug)]
pub struct MediaPosition {
    pub media_id: MediaId,
    /// The Media File playing
    pub media_file_id: MediaFileId,
    /// Through all the Media Files that the Media plays from
    pub position: Duration,
    /// How long those Media Files play
    pub duration: Duration,
    /// Whether the User reached the Credits of the last Media File that the Media plays from
    pub has_reached_credits: bool,
    pub resume_point: ResumePoint,
}

impl MediaPosition {
    /// Returns whether the User finished the Media: they reached its Credits, or played 90% of it,
    /// which leaves out most of those that WatchClub didn't find.
    fn is_watched(&self) -> bool {
        self.has_reached_credits || self.position * 10 >= self.duration * 9
    }
}

/// Where a User stopped in a Media: in the Media File that starts with this Part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResumePoint {
    pub part_number: i32,
    /// In that Media File
    pub position: Duration,
}

/// A Media that a User stopped in, and where.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LastPlayed {
    pub media_id: MediaId,
    /// None once the Media File is gone
    pub media_file_id: Option<MediaFileId>,
    pub resume_point: ResumePoint,
}

/// The Media of a Content that a User marks as watched or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WatchedScope {
    /// Every Media of the Content
    All,
    /// One group, such as a TV Show's season
    Group { group_number: i32 },
    /// One Media, such as a TV Show Episode
    Media { media_id: MediaId },
}

impl WatchedScope {
    /// Returns the group and the Media that the queries keep, where None keeps them all.
    const fn filters(self) -> (Option<i32>, Option<MediaId>) {
        match self {
            Self::All => (None, None),
            Self::Group { group_number } => (Some(group_number), None),
            Self::Media { media_id } => (None, Some(media_id)),
        }
    }
}

/// The reason nothing was marked as watched or not.
#[derive(Debug, thiserror::Error)]
pub enum MarkError {
    /// The Content, or what the scope names in it, doesn't exist
    #[error("no such Content, season or Media")]
    NotFound,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// Returns the User's progress in each Content, by Content. The apps ask about the Contents of a
/// screen at once, so one call answers them all. It leaves out the IDs that aren't Contents.
#[tracing::instrument(skip_all, fields(content.count = content_ids.len()))]
pub async fn progress_by_content(
    db: &Pool,
    user_id: UserId,
    content_ids: &[ContentId],
) -> anyhow::Result<HashMap<ContentId, ContentWatchProgress>> {
    let progress_by_content = read_progress_with_next_media(db, user_id, content_ids).await?;
    Ok(progress_by_content
        .into_iter()
        .map(|(content_id, it)| (content_id, it.progress))
        .collect())
}

/// Reads the User's progress in each Content, and in the Media they watch next in it, by Content.
async fn read_progress_with_next_media(
    db: &Pool,
    user_id: UserId,
    content_ids: &[ContentId],
) -> anyhow::Result<HashMap<ContentId, ProgressWithNextMedia>> {
    // Continue Watching asks about none for a User who watched nothing lately
    if content_ids.is_empty() {
        return Ok(HashMap::new());
    }

    let rows = sqlx::query!(
        r#"
        WITH content_media AS (
            SELECT m.id, m.content_id, m.media_type, m.group_number, m.number_in_group,
                o.watching_order, r.is_released,
                r.is_released OR EXISTS (SELECT FROM media_in_library i WHERE i.media_id = m.id)
                    AS is_released_or_in_library,
                w.is_watched, w.last_watched_at, w.position, w.duration
            FROM media m
            JOIN media_in_watching_order o ON o.media_id = m.id
            JOIN media_releases r ON r.media_id = m.id
            LEFT JOIN watch_progress w ON w.media_id = m.id AND w.user_id = $2
            WHERE m.content_id = ANY($1)
        ),
        progress AS (
            SELECT content_id, count(last_watched_at) > 0 AS is_started,
                bool_or(is_released) AS can_mark_watched,
                -- A TV Show's percentage, null when nothing is released
                100 * count(*) FILTER (WHERE is_released AND is_watched)
                    / nullif(count(*) FILTER (WHERE is_released), 0) AS percent_of_media_watched,
                bool_or(is_watched OR position * 100 >= duration * $3::integer)
                    AS has_media_to_continue_from
            FROM content_media
            GROUP BY content_id
        ),
        -- Marking a season gives its Episodes the same time, as playing a file of two does: the
        -- last one counts
        last_watched AS (
            SELECT DISTINCT ON (content_id) content_id, id, watching_order
            FROM content_media
            WHERE last_watched_at IS NOT NULL
            ORDER BY content_id, last_watched_at DESC, watching_order DESC
        ),
        -- The last watched Media while it has a position, else the next one after it, watched or not,
        -- else the first one not watched, else the first. The next one and the one not watched are
        -- released or in the Library. Before the User starts any, it's the first
        next_media AS (
            SELECT DISTINCT ON (m.content_id) m.content_id, m.id, m.group_number, m.number_in_group,
                m.media_type,
                floor(100 * extract(epoch FROM m.position) / extract(epoch FROM m.duration))::integer
                    AS percent,
                extract(epoch FROM m.duration - m.position)::integer AS seconds_left
            FROM content_media m
            LEFT JOIN last_watched l ON l.content_id = m.content_id
            WHERE m.media_type <> 'ebook'
            ORDER BY m.content_id,
                CASE
                    WHEN (m.id = l.id AND m.position IS NOT NULL)
                        OR (m.watching_order > l.watching_order AND m.is_released_or_in_library)
                        THEN 1
                    WHEN l.id IS NOT NULL AND m.is_released_or_in_library
                        AND m.is_watched IS NOT TRUE
                        THEN 2
                    ELSE 3
                END,
                m.watching_order
        )
        SELECT c.id AS "id!", coalesce(p.is_started, false) AS "is_started!",
            w.content_id IS NOT NULL AS "is_watched!",
            coalesce(p.can_mark_watched, false) AS "can_mark_watched!",
            coalesce(p.has_media_to_continue_from, false) AS "has_media_to_continue_from!",
            n.id AS "next_media_id?", n.group_number AS "group_number?",
            n.number_in_group AS "number_in_group?",
            EXISTS (SELECT FROM media_in_library i WHERE i.media_id = n.id) AS "is_in_library!",
            n.percent AS "next_media_percent?", n.seconds_left AS "next_media_seconds_left?",
            CASE
                WHEN n.media_type <> 'tv_show_episode' THEN n.percent
                WHEN p.is_started AND w.content_id IS NULL THEN p.percent_of_media_watched
            END::integer AS percent
        FROM contents c
        LEFT JOIN progress p ON p.content_id = c.id
        LEFT JOIN watched_contents w ON w.user_id = $2 AND w.content_id = c.id
        LEFT JOIN next_media n ON n.content_id = c.id
        WHERE c.id = ANY($1)
        "#,
        content_ids as &[ContentId],
        user_id as UserId,
        i32::from(MIN_PERCENT_TO_COUNT),
    )
    .with_operation("SELECT", "watch_progress")
    .fetch_all(db)
    .await
    .context("failed to read a User's progress in Contents")?;

    let progress_by_content = rows.into_iter().map(|row| {
        let percent = row.percent.map(u8::try_from).transpose()?;
        let next_media_percent = row.next_media_percent.map(u8::try_from).transpose()?;
        let next_media_seconds_left = row.next_media_seconds_left.map(u32::try_from).transpose()?;
        let status = if row.is_watched {
            WatchStatus::Watched
        } else if row.is_started {
            WatchStatus::InProgress
        } else {
            WatchStatus::NotStarted
        };
        let next_media = row.next_media_id.map(|id| NextMedia {
            id,
            group_number: row.group_number,
            number_in_group: row.number_in_group,
            is_in_library: row.is_in_library,
            can_resume: next_media_percent.is_some(),
        });
        let progress = ProgressWithNextMedia {
            progress: ContentWatchProgress {
                status,
                next_media,
                percent,
                can_mark_watched: row.can_mark_watched,
            },
            has_media_to_continue_from: row.has_media_to_continue_from,
            next_media_percent,
            next_media_seconds_left,
        };
        Ok((row.id, progress))
    });
    progress_by_content.collect()
}

/// Returns the User's progress in each Media of the Content they started, by Media. None when
/// there's no such Content.
#[tracing::instrument(skip_all, fields(content.id = %content_id))]
pub async fn progress_by_media(
    db: &Pool,
    user_id: UserId,
    content_id: ContentId,
) -> anyhow::Result<HashMap<MediaId, MediaWatchProgress>> {
    let rows = sqlx::query!(
        r#"
        SELECT w.media_id, w.is_watched,
            floor(100 * extract(epoch FROM w.position) / extract(epoch FROM w.duration))::integer
                AS percent
        FROM watch_progress w
        JOIN media m ON m.id = w.media_id
        WHERE w.user_id = $1 AND m.content_id = $2
        "#,
        user_id as UserId,
        content_id as ContentId,
    )
    .with_operation("SELECT", "watch_progress")
    .fetch_all(db)
    .await
    .context("failed to read a User's progress in a Content's Media")?;

    let progress_by_media = rows.into_iter().map(|row| {
        let progress = MediaWatchProgress {
            is_watched: row.is_watched,
            percent: row.percent.map(u8::try_from).transpose()?,
        };
        Ok((row.media_id, progress))
    });
    progress_by_media.collect()
}

/// Returns the Content's Watchers, the last watched first: the Users who watched one of its Media, or
/// are at least `MIN_PERCENT_TO_COUNT` into one. None when there's no such Content.
#[tracing::instrument(skip_all, fields(content.id = %content_id))]
pub async fn list_watchers(db: &Pool, content_id: ContentId) -> anyhow::Result<Vec<Watcher>> {
    let rows = sqlx::query!(
        r#"
        WITH watchers AS (
            SELECT w.user_id, max(w.last_watched_at) AS last_watched_at
            FROM watch_progress w
            JOIN media m ON m.id = w.media_id
            WHERE m.content_id = $1
                AND (w.is_watched OR w.position * 100 >= w.duration * $2::integer)
            GROUP BY w.user_id
        )
        SELECT u.id, u.username, u.profile_picture_id, w.last_watched_at AS "last_watched_at!",
            c.content_id IS NOT NULL AS "is_watched!"
        FROM watchers w
        JOIN users u ON u.id = w.user_id
        LEFT JOIN watched_contents c ON c.user_id = u.id AND c.content_id = $1
        ORDER BY w.last_watched_at DESC, u.username
        "#,
        content_id as ContentId,
        i32::from(MIN_PERCENT_TO_COUNT),
    )
    .with_operation("SELECT", "watch_progress")
    .fetch_all(db)
    .await
    .context("failed to list a Content's Watchers")?;

    let watchers = rows.into_iter().map(|row| Watcher {
        user: UserSummary {
            id: row.id,
            username: row.username,
            profile_picture_id: row.profile_picture_id,
        },
        is_watched: row.is_watched,
        last_watched_at: row.last_watched_at.to_jiff(),
    });
    Ok(watchers.collect())
}

/// Returns where the User stopped in the last of these Media they played, among those with a
/// position, in the caller's snapshot. Those that a Media File holds play at once: the first in watching order then counts, as
/// it's where the file starts.
#[tracing::instrument(skip_all, fields(media.count = media_ids.len()))]
pub async fn last_played(
    transaction: &mut Transaction,
    user_id: UserId,
    media_ids: &[MediaId],
) -> anyhow::Result<Option<LastPlayed>> {
    let row = sqlx::query!(
        r#"
        SELECT w.media_id, w.last_media_file_id, w.resume_part_number AS "resume_part_number!",
            extract(epoch FROM w.resume_position)::float8 AS "resume_seconds!"
        FROM watch_progress w
        JOIN media_in_watching_order o ON o.media_id = w.media_id
        WHERE w.user_id = $1 AND w.media_id = ANY($2) AND w.position IS NOT NULL
        ORDER BY w.last_watched_at DESC, o.watching_order
        LIMIT 1
        "#,
        user_id as UserId,
        media_ids as &[MediaId],
    )
    .with_operation("SELECT", "watch_progress")
    .fetch_optional(&mut *transaction)
    .await
    .context("failed to read where a User stopped")?;

    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some(LastPlayed {
        media_id: row.media_id,
        media_file_id: row.last_media_file_id,
        resume_point: ResumePoint {
            part_number: row.resume_part_number,
            position: Duration::try_from_secs_f64(row.resume_seconds)?,
        },
    }))
}

/// Returns the Media File the User last played of the Media's Content, among those still there in
/// the caller's snapshot.
#[tracing::instrument(skip_all, fields(media.id = %media_id))]
pub async fn last_media_file_of_content(
    transaction: &mut Transaction,
    user_id: UserId,
    media_id: MediaId,
) -> anyhow::Result<Option<MediaFileId>> {
    sqlx::query_scalar!(
        r#"
        SELECT w.last_media_file_id AS "last_media_file_id!: MediaFileId"
        FROM media m
        JOIN media_in_watching_order o ON o.content_id = m.content_id
        JOIN watch_progress w ON w.media_id = o.media_id AND w.user_id = $1
        WHERE m.id = $2 AND w.last_media_file_id IS NOT NULL
        ORDER BY w.last_watched_at DESC, o.watching_order DESC
        LIMIT 1
        "#,
        user_id as UserId,
        media_id as MediaId,
    )
    .with_operation("SELECT", "watch_progress")
    .fetch_optional(&mut *transaction)
    .await
    .context("failed to read the Media File a User last played of a Content")
}

/// Saves how far the User is in each of these Media, which they're playing at once: a Media File
/// can hold several. From 90%, or from its Credits, a Media is Watched, and its position clears so
/// that it plays from its beginning next time. A Content that the User hid from Continue Watching comes back to it.
///
/// The User's apps reload the Content's progress when a Media starts, passes 10% or is Watched, or
/// when the Content comes back, rather than at each position, as the Player reports one every 10
/// seconds. A Media that the User just finished joins the Activity Feed, which everyone's apps then
/// reload.
#[tracing::instrument(skip_all, fields(media.count = positions.len()))]
pub async fn record(
    context: &AppContext,
    user_id: UserId,
    positions: &[MediaPosition],
) -> anyhow::Result<()> {
    let db = &context.db;
    // Most positions finish nothing, and need no transaction
    let can_finish_media = positions.iter().any(MediaPosition::is_watched);
    let (changed_content_ids, has_feed_changed) = if can_finish_media {
        // Together, as a lost Feed Event would never come back: only the first position past
        // 90%, or in the Credits, finishes the Media
        let mut transaction = db.begin().await.context("failed to start a transaction")?;
        let saved = save_positions(
            transaction.with_operation("INSERT", "watch_progress"),
            user_id,
            positions,
        )
        .await?;
        let has_feed_changed =
            activity_feed::add_finished_media(&mut transaction, user_id, &saved.finished_media_ids)
                .await?;
        transaction
            .commit()
            .await
            .context("failed to save the Media a User finished")?;
        (saved.changed_content_ids, has_feed_changed)
    } else {
        let saved = save_positions(
            db.with_operation("INSERT", "watch_progress"),
            user_id,
            positions,
        )
        .await?;
        (saved.changed_content_ids, false)
    };

    for content_id in changed_content_ids {
        context.changes.publish(
            Change::WatchProgress { content_id },
            Audience::User(user_id),
        );
    }
    if has_feed_changed {
        context
            .changes
            .publish(Change::ActivityFeed, Audience::Everyone);
    }
    Ok(())
}

/// What saving a User's positions changed.
struct SavedPositions {
    /// The Contents whose progress the User's apps have to reload
    changed_content_ids: Vec<ContentId>,
    /// The Media that these positions finished, rather than those that already were
    finished_media_ids: Vec<MediaId>,
}

/// Does `record`'s work in `watch_progress`. The caller names the query with `with_operation` on what
/// it passes, the pool or its transaction: naming it here would need to know which it is.
async fn save_positions(
    db: impl PgExecutor<'_>,
    user_id: UserId,
    positions: &[MediaPosition],
) -> anyhow::Result<SavedPositions> {
    let mut media_ids = Vec::with_capacity(positions.len());
    let mut media_file_ids = Vec::with_capacity(positions.len());
    let mut are_watched = Vec::with_capacity(positions.len());
    let mut position_seconds = Vec::with_capacity(positions.len());
    let mut duration_seconds = Vec::with_capacity(positions.len());
    let mut resume_part_numbers = Vec::with_capacity(positions.len());
    let mut resume_seconds = Vec::with_capacity(positions.len());

    for position in positions {
        media_ids.push(position.media_id);
        media_file_ids.push(position.media_file_id);
        are_watched.push(position.is_watched());

        let unfinished = (!position.is_watched()).then_some(position);
        position_seconds.push(unfinished.map(|it| it.position.as_secs_f64()));
        duration_seconds.push(unfinished.map(|it| it.duration.as_secs_f64()));
        resume_part_numbers.push(unfinished.map(|it| it.resume_point.part_number));
        resume_seconds.push(unfinished.map(|it| it.resume_point.position.as_secs_f64()));
    }

    let rows = sqlx::query!(
        r#"
        WITH saved AS (
            INSERT INTO watch_progress AS w (
                user_id, media_id, last_media_file_id, is_watched, position, duration,
                resume_part_number, resume_position, last_watched_at
            )
            SELECT $1, p.media_id, p.media_file_id, p.is_watched,
                make_interval(secs => p.position_seconds),
                make_interval(secs => p.duration_seconds), p.resume_part_number,
                make_interval(secs => p.resume_seconds), now()
            FROM unnest(
                $2::uuid[], $3::uuid[], $4::boolean[], $5::float8[], $6::float8[], $7::integer[],
                $8::float8[]
            ) AS p (
                media_id, media_file_id, is_watched, position_seconds, duration_seconds,
                resume_part_number, resume_seconds
            )
            -- In the same order as `save_watched`, so that they can't deadlock
            ORDER BY p.media_id
            ON CONFLICT (user_id, media_id) DO UPDATE
            SET last_media_file_id = excluded.last_media_file_id,
                -- Playing a Watched Media again keeps it Watched
                is_watched = w.is_watched OR excluded.is_watched,
                position = excluded.position,
                duration = excluded.duration,
                resume_part_number = excluded.resume_part_number,
                resume_position = excluded.resume_position,
                last_watched_at = excluded.last_watched_at
            RETURNING new.media_id,
                -- It started, whether for the first time or again, or is now Watched
                (old.position IS NULL) <> (new.position IS NULL)
                    OR old.is_watched IS DISTINCT FROM new.is_watched
                    -- Or it's now far enough to continue from
                    OR (
                        old.position * 100 < old.duration * $9::integer
                        AND new.position * 100 >= new.duration * $9::integer
                    )
                    AS is_worth_a_reload,
                -- The next ones, during the end credits, find it without a position
                new.position IS NULL AND (old.media_id IS NULL OR old.position IS NOT NULL)
                    AS is_finished
        ),
        saved_contents AS (
            SELECT m.content_id,
                -- Null for a Media that had no position and still has none
                coalesce(bool_or(saved.is_worth_a_reload), false) AS is_worth_a_reload,
                coalesce(array_agg(m.id) FILTER (WHERE saved.is_finished), '{}')
                    AS finished_media_ids
            FROM saved
            JOIN media m ON m.id = saved.media_id
            GROUP BY m.content_id
        ),
        brought_back AS (
            DELETE FROM hidden_from_continue_watching h
            USING saved_contents s
            WHERE h.user_id = $1 AND h.content_id = s.content_id
            RETURNING h.content_id
        )
        SELECT s.content_id,
            s.is_worth_a_reload
                OR EXISTS (SELECT FROM brought_back b WHERE b.content_id = s.content_id)
                AS "has_changed!",
            s.finished_media_ids AS "finished_media_ids!: Vec<MediaId>"
        FROM saved_contents s
        "#,
        user_id as UserId,
        &media_ids as &[MediaId],
        &media_file_ids as &[MediaFileId],
        &are_watched,
        &position_seconds as &[Option<f64>],
        &duration_seconds as &[Option<f64>],
        &resume_part_numbers as &[Option<i32>],
        &resume_seconds as &[Option<f64>],
        i32::from(MIN_PERCENT_TO_COUNT),
    )
    .fetch_all(db)
    .await
    .context("failed to save a User's position in Media")?;

    Ok(SavedPositions {
        changed_content_ids: rows
            .iter()
            .filter(|row| row.has_changed)
            .map(|row| row.content_id)
            .collect(),
        finished_media_ids: rows
            .into_iter()
            .flat_map(|row| row.finished_media_ids)
            .collect(),
    })
}

/// Marks what the scope names in the Content as watched by the User, or as not watched, which
/// clears their progress. Marking as watched leaves out the TV Show Episodes that aren't released,
/// so it can change nothing. The User's apps then reload the Content's progress.
#[tracing::instrument(skip_all, fields(content.id = %content_id))]
pub async fn mark(
    context: &AppContext,
    user_id: UserId,
    content_id: ContentId,
    scope: WatchedScope,
    is_watched: bool,
) -> Result<(), MarkError> {
    let db = &context.db;
    if !scope_exists(db, content_id, scope).await? {
        return Err(MarkError::NotFound);
    }

    if is_watched {
        save_watched(db, user_id, content_id, scope).await?;
    } else {
        clear_progress(db, user_id, content_id, scope).await?;
    }

    context.changes.publish(
        Change::WatchProgress { content_id },
        Audience::User(user_id),
    );
    Ok(())
}

/// Returns whether the Content exists, with the season or the Media the scope names.
async fn scope_exists(
    db: &Pool,
    content_id: ContentId,
    scope: WatchedScope,
) -> anyhow::Result<bool> {
    let (group_number, media_id) = scope.filters();
    sqlx::query_scalar!(
        r#"
        SELECT EXISTS (
            SELECT
            FROM contents c
            LEFT JOIN media m ON m.content_id = c.id
            WHERE c.id = $1
                AND ($2::integer IS NULL OR m.group_number = $2)
                AND ($3::uuid IS NULL OR m.id = $3)
        ) AS "exists!"
        "#,
        content_id as ContentId,
        group_number,
        media_id as Option<MediaId>,
    )
    .with_operation("SELECT", "contents")
    .fetch_one(db)
    .await
    .context("failed to find what to mark in a Content")
}

/// Saves that the User watched the released Media of the scope, those already Watched included:
/// they watch next what follows the last one they marked. Their positions clear, as there's nothing
/// left to resume.
async fn save_watched(
    db: &Pool,
    user_id: UserId,
    content_id: ContentId,
    scope: WatchedScope,
) -> anyhow::Result<()> {
    let (group_number, media_id) = scope.filters();
    sqlx::query!(
        r#"
        INSERT INTO watch_progress (user_id, media_id, is_watched, last_watched_at)
        SELECT $1, m.id, true, now()
        FROM media m
        JOIN media_releases r ON r.media_id = m.id
        WHERE m.content_id = $2
            AND ($3::integer IS NULL OR m.group_number = $3)
            AND ($4::uuid IS NULL OR m.id = $4)
            AND r.is_released
        -- Two of these at once lock a User's rows in the same order, so they can't deadlock
        ORDER BY m.id
        ON CONFLICT (user_id, media_id) DO UPDATE
        SET is_watched = excluded.is_watched, last_watched_at = excluded.last_watched_at,
            position = NULL, duration = NULL, resume_part_number = NULL, resume_position = NULL
        "#,
        user_id as UserId,
        content_id as ContentId,
        group_number,
        media_id as Option<MediaId>,
    )
    .with_operation("INSERT", "watch_progress")
    .execute(db)
    .await
    .context("failed to mark Media as watched")?;
    Ok(())
}

/// Clears the User's progress in every Media of the scope, released or not.
async fn clear_progress(
    db: &Pool,
    user_id: UserId,
    content_id: ContentId,
    scope: WatchedScope,
) -> anyhow::Result<()> {
    let (group_number, media_id) = scope.filters();
    sqlx::query!(
        r#"
        DELETE FROM watch_progress w
        USING media m
        WHERE w.user_id = $1
            AND m.id = w.media_id
            AND m.content_id = $2
            AND ($3::integer IS NULL OR m.group_number = $3)
            AND ($4::uuid IS NULL OR m.id = $4)
        "#,
        user_id as UserId,
        content_id as ContentId,
        group_number,
        media_id as Option<MediaId>,
    )
    .with_operation("DELETE", "watch_progress")
    .execute(db)
    .await
    .context("failed to mark Media as not watched")?;
    Ok(())
}
