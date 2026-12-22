//! Continue Watching: the Contents a User is in the middle of, which Home shows, and hiding one of
//! them.
//!
//! It's worked out when it's read, as the rest of a User's progress. One query finds the Contents
//! they watched lately, and `watch_progress` then says what comes next in each.

use anyhow::Context;
use serde::Serialize;
use sqlx::types::Json;
use sqlx_otel::QueryAnnotateExt;
use utoipa::ToSchema;

use super::{NextMedia, ProgressWithNextMedia, WatchStatus};
use crate::{
    AppContext,
    changes::{Audience, Change},
    db::Pool,
    domain::{
        accounts::{preferences::Locale, users::UserId},
        contents::{ContentId, ContentType, ExternalContentId, Image},
    },
};

/// How long a Content stays after its User last played or marked it
const MAX_DAYS_SINCE_WATCHED: i32 = 90;

/// How far into a Media a User gets before it counts: under that, they only tried it
const MIN_PERCENT: u8 = 10;

/// A Content the User is in the middle of, and where they are in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct ContinueWatchingItem {
    pub content: ContinueWatchingContent,
    /// What the User watches next, in the Library or not
    pub next_media: NextMedia,
    /// How far into `next_media` they are, from 0 to 100, or null when they haven't started it
    #[schema(required = true)]
    pub percent: Option<u8>,
    /// How long is left of `next_media`, or null when they haven't started it
    #[schema(required = true)]
    pub seconds_left: Option<u32>,
}

/// The Content of a Continue Watching item, with its texts in one Locale.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct ContinueWatchingContent {
    pub id: ContentId,
    #[serde(flatten)]
    pub external_content_id: ExternalContentId,
    pub title: String,
    #[schema(required = true)]
    pub poster: Option<Image>,
    #[schema(required = true)]
    pub backdrop: Option<Image>,
}

/// The reason a Content wasn't hidden.
#[derive(Debug, thiserror::Error)]
pub enum HideError {
    #[error("no such Content")]
    NotFound,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// Returns the User's Continue Watching, the last watched first, with its texts in the Locale.
#[tracing::instrument(skip_all)]
pub async fn list(
    db: &Pool,
    user_id: UserId,
    locale: Locale,
) -> anyhow::Result<Vec<ContinueWatchingItem>> {
    let contents = read_lately_watched(db, user_id, locale).await?;
    let content_ids: Vec<ContentId> = contents.iter().map(|content| content.id).collect();
    let mut progress_by_content =
        super::read_progress_with_next_media(db, user_id, &content_ids).await?;

    let items = contents.into_iter().filter_map(|content| {
        let progress = progress_by_content.remove(&content.id)?;
        item_to_continue(content, progress)
    });
    Ok(items.collect())
}

/// Hides the Content from the User's Continue Watching, until they play it again. The User's apps
/// then reload it.
#[tracing::instrument(skip_all, fields(content.id = %content_id))]
pub async fn hide(
    context: &AppContext,
    user_id: UserId,
    content_id: ContentId,
) -> Result<(), HideError> {
    // The foreign key rejects an unknown Content, rather than reading it first
    let inserted = sqlx::query!(
        r#"
        INSERT INTO hidden_from_continue_watching (user_id, content_id)
        VALUES ($1, $2)
        ON CONFLICT (user_id, content_id) DO NOTHING
        "#,
        user_id as UserId,
        content_id as ContentId,
    )
    .with_operation("INSERT", "hidden_from_continue_watching")
    .execute(&context.db)
    .await;
    match inserted {
        Err(sqlx::Error::Database(error))
            if error.constraint() == Some("hidden_from_continue_watching_content_id_fkey") =>
        {
            return Err(HideError::NotFound);
        }
        other => other.context("failed to hide a Content from Continue Watching")?,
    };

    context.changes.publish(
        Change::WatchProgress { content_id },
        Audience::User(user_id),
    );
    Ok(())
}

/// Reads the Contents that may be in the User's Continue Watching, the last watched first: those
/// they watched lately and didn't hide, with a Media they finished or got far enough into.
async fn read_lately_watched(
    db: &Pool,
    user_id: UserId,
    locale: Locale,
) -> anyhow::Result<Vec<ContinueWatchingContent>> {
    let rows = sqlx::query!(
        r#"
        WITH lately_watched AS (
            SELECT m.content_id, max(w.last_watched_at) AS last_watched_at
            FROM watch_progress w
            JOIN media m ON m.id = w.media_id
            WHERE w.user_id = $1
            GROUP BY m.content_id
            HAVING max(w.last_watched_at) >= now() - make_interval(days => $3)
                AND bool_or(w.is_watched OR w.position * 100 >= w.duration * $4::integer)
        )
        SELECT c.id, c.content_type, c.main_external_id, l.title, l.poster, c.backdrop
        FROM lately_watched w
        JOIN contents c ON c.id = w.content_id
        JOIN content_localizations l ON l.content_id = c.id AND l.locale = $2
        WHERE NOT EXISTS (
            SELECT
            FROM hidden_from_continue_watching h
            WHERE h.user_id = $1 AND h.content_id = c.id
        )
        ORDER BY w.last_watched_at DESC, c.id
        "#,
        user_id as UserId,
        locale as Locale,
        MAX_DAYS_SINCE_WATCHED,
        i32::from(MIN_PERCENT),
    )
    .with_operation("SELECT", "watch_progress")
    .fetch_all(db)
    .await
    .context("failed to read the Contents a User watched lately")?;

    let contents = rows.into_iter().map(|row| {
        Ok(ContinueWatchingContent {
            id: row.id,
            external_content_id: ExternalContentId::from_saved(
                row.content_type,
                &row.main_external_id,
            )?,
            title: row.title,
            poster: row.poster.map(|Json(poster)| poster),
            backdrop: row.backdrop.map(|Json(backdrop)| backdrop),
        })
    });
    contents.collect()
}

/// Returns the lately watched Content as Continue Watching shows it, or None when the User has
/// nothing to continue in it, such as a Movie they finished, or a Book.
fn item_to_continue(
    content: ContinueWatchingContent,
    ProgressWithNextMedia {
        progress,
        next_media_percent,
        next_media_seconds_left,
    }: ProgressWithNextMedia,
) -> Option<ContinueWatchingItem> {
    let is_in_next_media = next_media_percent.is_some_and(|percent| percent >= MIN_PERCENT);
    let is_tv_show_in_progress = content.external_content_id.content_type() == ContentType::TvShow
        && progress.status == WatchStatus::InProgress;
    if !is_in_next_media && !is_tv_show_in_progress {
        return None;
    }

    Some(ContinueWatchingItem {
        content,
        next_media: progress.next_media?,
        percent: next_media_percent,
        seconds_left: next_media_seconds_left,
    })
}
