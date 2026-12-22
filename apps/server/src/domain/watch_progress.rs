//! Watch Progress: what each User watched, and what they watch next.
//!
//! It's saved per Media, so a Content's is worked out when it's read. A TV Show's then follows the
//! Episodes that come out, without anything to update. What a User watches next only depends on
//! what they watched: when it isn't in the Library, `is_in_library` says so, and Play waits for it.

use std::collections::HashMap;

use anyhow::Context;
use jiff::{Timestamp, civil::Date, tz::TimeZone};
use jiff_sqlx::ToSqlx;
use serde::{Deserialize, Serialize};
use sqlx_otel::QueryAnnotateExt;
use utoipa::ToSchema;

use crate::{
    AppContext,
    changes::{Audience, Change},
    db::Pool,
    domain::{
        accounts::users::UserId,
        contents::{ContentId, MediaId},
    },
};

/// How far a User got in a Content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum WatchStatus {
    NotStarted,
    /// A TV Show with an Episode Watched, but not all its released ones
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
}

/// A User's progress in a Media they started.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct MediaWatchProgress {
    pub is_watched: bool,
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
    let rows = sqlx::query!(
        r#"
        WITH content_media AS (
            SELECT m.id, m.content_id, m.media_type, m.group_number, m.number_in_group,
                o.watching_order, w.is_watched, w.last_watched_at,
                -- Only a TV Show waits for its Episodes to come out, as in `mark`
                m.media_type <> 'tv_show_episode' OR coalesce(m.release_date <= $3, false)
                    AS is_released
            FROM media m
            JOIN media_in_watching_order o ON o.media_id = m.id
            LEFT JOIN watch_progress w ON w.media_id = m.id AND w.user_id = $2
            WHERE m.content_id = ANY($1)
        ),
        progress AS (
            SELECT content_id, count(last_watched_at) > 0 AS is_started,
                -- Null, rather than true, when nothing is released
                bool_and(coalesce(is_watched, false)) FILTER (WHERE is_released) AS is_watched,
                bool_or(is_released) AS can_mark_watched
            FROM content_media
            GROUP BY content_id
        ),
        -- Marking a season gives its Episodes the same time: the last one counts
        last_watched AS (
            SELECT DISTINCT ON (content_id) content_id, watching_order
            FROM content_media
            WHERE last_watched_at IS NOT NULL
            ORDER BY content_id, last_watched_at DESC, watching_order DESC
        ),
        -- The first Media after the last watched that the User can expect to watch, else the first
        next_media AS (
            SELECT DISTINCT ON (m.content_id) m.content_id, m.id, m.group_number, m.number_in_group
            FROM content_media m
            LEFT JOIN last_watched l ON l.content_id = m.content_id
            WHERE m.media_type <> 'ebook'
            ORDER BY m.content_id,
                coalesce(m.watching_order > l.watching_order, false)
                    AND (
                        m.is_released
                        OR EXISTS (SELECT FROM media_in_library i WHERE i.media_id = m.id)
                    ) DESC,
                m.watching_order
        )
        SELECT c.id, coalesce(p.is_started, false) AS "is_started!",
            coalesce(p.is_watched, false) AS "is_watched!",
            coalesce(p.can_mark_watched, false) AS "can_mark_watched!",
            n.id AS "next_media_id?", n.group_number AS "group_number?",
            n.number_in_group AS "number_in_group?",
            EXISTS (SELECT FROM media_in_library i WHERE i.media_id = n.id) AS "is_in_library!"
        FROM contents c
        LEFT JOIN progress p ON p.content_id = c.id
        LEFT JOIN next_media n ON n.content_id = c.id
        WHERE c.id = ANY($1)
        "#,
        content_ids as &[ContentId],
        user_id as UserId,
        today().to_sqlx(),
    )
    .with_operation("SELECT", "watch_progress")
    .fetch_all(db)
    .await
    .context("failed to read a User's progress in Contents")?;

    let progress_by_content = rows.into_iter().map(|row| {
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
        });
        let progress = ContentWatchProgress {
            status,
            next_media,
            can_mark_watched: row.can_mark_watched,
        };
        (row.id, progress)
    });
    Ok(progress_by_content.collect())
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
        SELECT w.media_id, w.is_watched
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
        };
        (row.media_id, progress)
    });
    Ok(progress_by_media.collect())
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
/// they watch next what follows the last one they marked.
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
        WHERE m.content_id = $2
            AND ($3::integer IS NULL OR m.group_number = $3)
            AND ($4::uuid IS NULL OR m.id = $4)
            AND (m.media_type <> 'tv_show_episode' OR m.release_date <= $5)
        -- Every change locks a User's rows in this order, so that two at once can't deadlock
        ORDER BY m.id
        ON CONFLICT (user_id, media_id) DO UPDATE
        SET is_watched = excluded.is_watched, last_watched_at = excluded.last_watched_at
        "#,
        user_id as UserId,
        content_id as ContentId,
        group_number,
        media_id as Option<MediaId>,
        today().to_sqlx(),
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
        -- Locks the rows in the order `save_watched` does
        WITH cleared AS (
            SELECT w.media_id
            FROM watch_progress w
            JOIN media m ON m.id = w.media_id
            WHERE w.user_id = $1
                AND m.content_id = $2
                AND ($3::integer IS NULL OR m.group_number = $3)
                AND ($4::uuid IS NULL OR m.id = $4)
            ORDER BY w.media_id
            FOR UPDATE OF w
        )
        DELETE FROM watch_progress w
        USING cleared
        WHERE w.user_id = $1 AND w.media_id = cleared.media_id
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

/// Returns today in UTC: an Episode is released from its release date on.
fn today() -> Date {
    Timestamp::now().to_zoned(TimeZone::UTC).date()
}
