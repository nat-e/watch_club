//! Playback Sessions: what a User is watching now, on one Screen at a time.
//!
//! Every Player plays through `play`, which makes it the Screen. The Player that was one before
//! hears of it over the changes stream and stops. Until it does, `record_position` refuses what it
//! reports, so that it can't move the User's Watch Progress.
//!
//! `playback` knows what a Media plays and what a position in it means: this domain only says which
//! Screen may play and report it.

use std::time::Duration;

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx_otel::QueryAnnotateExt;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    AppContext,
    changes::{Audience, Change},
    db::Pool,
    domain::{
        accounts::users::{CurrentUser, UserId},
        contents::MediaId,
        library::media_files::MediaFileId,
        playback::{self, GetPlaybackError, Playback},
    },
};

/// The unique ID of a Screen, which a Player gives itself when it opens and keeps until it closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(transparent)]
pub struct ScreenId(Uuid);

/// What a User is watching now, on one Screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct PlaybackSession {
    /// The Screen it plays on. Any other Player of the User stops
    pub screen_id: ScreenId,
}

/// The reason a Player's position isn't saved.
#[derive(Debug, thiserror::Error)]
pub enum RecordPositionError {
    /// There's no such video, or it holds no Media
    #[error("no such video in the Library")]
    NotFound,
    /// The User's Playback Session isn't on this Screen, such as once they played in another Player
    #[error("the User's Playback Session plays on another Screen")]
    PlayingElsewhere,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

impl From<playback::RecordPositionError> for RecordPositionError {
    fn from(error: playback::RecordPositionError) -> Self {
        match error {
            playback::RecordPositionError::NotFound => Self::NotFound,
            playback::RecordPositionError::Internal(error) => Self::Internal(error),
        }
    }
}

/// Plays the Media in the User's Player with this ID, and returns what it plays. That Player becomes
/// the Screen of their Playback Session, so the one that was stops. Playing again on the same Screen
/// takes nothing from anyone.
#[tracing::instrument(skip_all, fields(media.id = %media_id))]
pub async fn play(
    context: &AppContext,
    user: &CurrentUser,
    screen_id: ScreenId,
    media_id: MediaId,
) -> Result<Playback, GetPlaybackError> {
    // First, so that a Media that can't play doesn't stop the User's other Player
    let playback =
        playback::get_playback(&context.db, user.id, media_id, user.preferences.locale).await?;

    let has_moved = move_to_screen(&context.db, user.id, screen_id).await?;
    if has_moved {
        context
            .changes
            .publish(Change::PlaybackSession, Audience::User(user.id));
    }

    Ok(playback)
}

/// Saves where the User is in the Media File that this Player plays, in their Watch Progress, as
/// long as their Playback Session is on this Screen.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn record_position(
    context: &AppContext,
    user_id: UserId,
    screen_id: ScreenId,
    media_file_id: MediaFileId,
    position: Duration,
) -> Result<(), RecordPositionError> {
    // Another Screen can take the session just after this. The position is then saved all the same,
    // as if it had come a moment earlier
    let session = get_playback_session(&context.db, user_id).await?;
    if session.is_none_or(|session| session.screen_id != screen_id) {
        return Err(RecordPositionError::PlayingElsewhere);
    }

    playback::record_position(context, user_id, media_file_id, position).await?;
    Ok(())
}

/// Returns the User's Playback Session, or None when they never played anything.
#[tracing::instrument(skip_all)]
pub async fn get_playback_session(
    db: &Pool,
    user_id: UserId,
) -> anyhow::Result<Option<PlaybackSession>> {
    sqlx::query_as!(
        PlaybackSession,
        "SELECT screen_id FROM playback_sessions WHERE user_id = $1",
        user_id as UserId,
    )
    .with_operation("SELECT", "playback_sessions")
    .fetch_optional(db)
    .await
    .context("failed to read a User's Playback Session")
}

/// Moves the User's Playback Session to the Screen, starting it when they have none. Returns
/// whether it was elsewhere.
async fn move_to_screen(db: &Pool, user_id: UserId, screen_id: ScreenId) -> anyhow::Result<bool> {
    let moved = sqlx::query!(
        r#"
        INSERT INTO playback_sessions AS s (user_id, screen_id)
        VALUES ($1, $2)
        ON CONFLICT (user_id) DO UPDATE
        SET screen_id = excluded.screen_id
        WHERE s.screen_id <> excluded.screen_id
        "#,
        user_id as UserId,
        screen_id as ScreenId,
    )
    .with_operation("INSERT", "playback_sessions")
    .execute(db)
    .await
    .context("failed to move a User's Playback Session to a Screen")?;
    Ok(moved.rows_affected() > 0)
}
