//! The `playback_sessions` table: one row per User, which names the Screen that holds their Playback
//! Session, with what it plays when it's a TV.
//!
//! Each write names the Screen it expects to hold the session, so that one that lost it since
//! changes nothing.

use std::time::Duration;

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx_otel::QueryAnnotateExt;

use super::ScreenId;
use crate::{
    db::Pool,
    domain::{
        accounts::users::UserId,
        contents::{ContentId, MediaId},
        library::{media_files::MediaFileId, tracks::TrackId},
        playback::{MediaFileToPlay, PlayingTracks},
    },
};

/// A User's Playback Session, as its row says. The TV that holds it may have lost its connection
/// since.
pub(super) enum SavedSession {
    Player(ScreenId),
    Tv(SavedTv),
}

/// The TV that holds a Playback Session, with what it plays.
pub(super) struct SavedTv {
    pub(super) screen_id: ScreenId,
    pub(super) tv_name: String,
    /// The Content of the Media it plays
    pub(super) content_id: ContentId,
    pub(super) playing: NowPlaying,
}

/// What a TV plays. The server decides all of it but the position and the pause, which the TV
/// reports.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct NowPlaying {
    pub(super) media_id: MediaId,
    pub(super) media_file_id: MediaFileId,
    pub(super) tracks: PlayingTracks,
    /// The Quality the User picked, which this Media File may lack, or None for Auto
    pub(super) quality: Option<String>,
    /// In the Media File. Read from a row, it's the one now, as the TV played on since it reported it
    pub(super) position: Duration,
    pub(super) is_paused: bool,
}

/// What a report of a TV changed in its row.
pub(super) struct ReportChanges {
    pub(super) has_moved: bool,
    pub(super) has_paused_or_resumed: bool,
}

/// Returns the User's Playback Session, or None when they have none.
pub(super) async fn read_session(
    db: &Pool,
    user_id: UserId,
) -> anyhow::Result<Option<SavedSession>> {
    let row = sqlx::query!(
        r#"
        SELECT s.screen_id, s.tv_name, s.media_id, m.content_id AS "content_id?", s.media_file_id,
            s.audio_track_id, s.text_track_id, s.quality, s.is_paused,
            extract(
                epoch FROM s.position + CASE
                    WHEN s.is_paused THEN interval '0'
                    -- A report saved meanwhile can be a little later than this query's now()
                    ELSE greatest(interval '0', now() - s.position_updated_at)
                END
            )::float8 AS position_seconds
        FROM playback_sessions s
        LEFT JOIN media m ON m.id = s.media_id
        WHERE s.user_id = $1
        "#,
        user_id as UserId,
    )
    .with_operation("SELECT", "playback_sessions")
    .fetch_optional(db)
    .await
    .context("failed to read a User's Playback Session")?;
    let Some(row) = row else {
        return Ok(None);
    };

    // The table checks that a TV's row has them all, and a Player's none
    let session = match (
        row.tv_name,
        row.content_id,
        row.media_id,
        row.media_file_id,
        row.position_seconds,
        row.is_paused,
    ) {
        (
            Some(tv_name),
            Some(content_id),
            Some(media_id),
            Some(media_file_id),
            Some(position_seconds),
            Some(is_paused),
        ) => SavedSession::Tv(SavedTv {
            screen_id: row.screen_id,
            tv_name,
            content_id,
            playing: NowPlaying {
                media_id,
                media_file_id,
                tracks: PlayingTracks {
                    audio_track_id: row.audio_track_id,
                    text_track_id: row.text_track_id,
                },
                quality: row.quality,
                position: Duration::try_from_secs_f64(position_seconds)
                    .context("a TV's position doesn't fit a Duration")?,
                is_paused,
            },
        }),
        _ => SavedSession::Player(row.screen_id),
    };
    Ok(Some(session))
}

/// Returns whether the User's Playback Session is on this Screen.
pub(super) async fn is_on_screen(
    db: &Pool,
    user_id: UserId,
    screen_id: ScreenId,
) -> anyhow::Result<bool> {
    sqlx::query_scalar!(
        r#"
        SELECT EXISTS (
            SELECT FROM playback_sessions WHERE user_id = $1 AND screen_id = $2
        ) AS "exists!"
        "#,
        user_id as UserId,
        screen_id as ScreenId,
    )
    .with_operation("SELECT", "playback_sessions")
    .fetch_one(db)
    .await
    .context("failed to find the Screen of a User's Playback Session")
}

/// Moves the User's Playback Session to the Player, starting it when they have none. Returns
/// whether it was elsewhere.
pub(super) async fn move_to_player(
    db: &Pool,
    user_id: UserId,
    screen_id: ScreenId,
) -> anyhow::Result<bool> {
    let moved = sqlx::query!(
        r#"
        INSERT INTO playback_sessions AS s (user_id, screen_id)
        VALUES ($1, $2)
        ON CONFLICT (user_id) DO UPDATE
        SET screen_id = excluded.screen_id, tv_name = NULL, media_id = NULL, media_file_id = NULL,
            audio_track_id = NULL, text_track_id = NULL, quality = NULL, position = NULL,
            is_paused = NULL, position_updated_at = NULL
        WHERE s.screen_id <> excluded.screen_id
        "#,
        user_id as UserId,
        screen_id as ScreenId,
    )
    .with_operation("INSERT", "playback_sessions")
    .execute(db)
    .await
    .context("failed to move a User's Playback Session to a Player")?;
    Ok(moved.rows_affected() > 0)
}

/// Moves the User's Playback Session from the Player that cast it to the TV, which plays this.
/// Returns false when the Player no longer holds it, or when what plays went away since the cast:
/// its Media File, or one of its tracks.
pub(super) async fn move_to_tv(
    db: &Pool,
    user_id: UserId,
    from_screen_id: ScreenId,
    tv_screen_id: ScreenId,
    tv_name: &str,
    playing: &NowPlaying,
) -> anyhow::Result<bool> {
    let moved = sqlx::query!(
        r#"
        UPDATE playback_sessions
        SET screen_id = $3, tv_name = $4, media_id = $5, media_file_id = $6, audio_track_id = $7,
            text_track_id = $8, quality = $9, position = make_interval(secs => $10),
            is_paused = $11, position_updated_at = now()
        WHERE user_id = $1 AND screen_id = $2
        "#,
        user_id as UserId,
        from_screen_id as ScreenId,
        tv_screen_id as ScreenId,
        tv_name,
        playing.media_id as MediaId,
        playing.media_file_id as MediaFileId,
        playing.tracks.audio_track_id as Option<TrackId>,
        playing.tracks.text_track_id as Option<TrackId>,
        playing.quality,
        playing.position.as_secs_f64(),
        playing.is_paused,
    )
    .with_operation("UPDATE", "playback_sessions")
    .execute(db)
    .await;
    match moved {
        Err(sqlx::Error::Database(error)) if error.is_foreign_key_violation() => Ok(false),
        other => {
            let moved = other.context("failed to move a User's Playback Session to a TV")?;
            Ok(moved.rows_affected() > 0)
        }
    }
}

/// Returns whether the TV holds the User's Playback Session, whose position was updated in this last
/// while.
pub(super) async fn was_on_tv_within(
    db: &Pool,
    user_id: UserId,
    tv_screen_id: ScreenId,
    last_while: Duration,
) -> anyhow::Result<bool> {
    sqlx::query_scalar!(
        r#"
        SELECT EXISTS (
            SELECT
            FROM playback_sessions
            WHERE user_id = $1 AND screen_id = $2
                AND position_updated_at > now() - make_interval(secs => $3)
        ) AS "exists!"
        "#,
        user_id as UserId,
        tv_screen_id as ScreenId,
        last_while.as_secs_f64(),
    )
    .with_operation("SELECT", "playback_sessions")
    .fetch_one(db)
    .await
    .context("failed to find a TV's Playback Session")
}

/// Has the TV play another Media File, from its start, keeping the Quality picked. With
/// `ended_media_file_id`, only while it still plays that one. Returns false when the TV no longer
/// holds the session, or plays something else.
pub(super) async fn start_media_file(
    db: &Pool,
    user_id: UserId,
    tv: &SavedTv,
    ended_media_file_id: Option<MediaFileId>,
    media_file: &MediaFileToPlay,
    tracks: PlayingTracks,
) -> anyhow::Result<bool> {
    let started = sqlx::query!(
        r#"
        UPDATE playback_sessions
        SET media_id = $4, media_file_id = $5, audio_track_id = $6, text_track_id = $7,
            position = make_interval(secs => $8), is_paused = false, position_updated_at = now()
        WHERE user_id = $1 AND screen_id = $2 AND ($3::uuid IS NULL OR media_file_id = $3)
        "#,
        user_id as UserId,
        tv.screen_id as ScreenId,
        ended_media_file_id as Option<MediaFileId>,
        media_file.media.id as MediaId,
        media_file.media_file_id as MediaFileId,
        tracks.audio_track_id as Option<TrackId>,
        tracks.text_track_id as Option<TrackId>,
        media_file.start.as_secs_f64(),
    )
    .with_operation("UPDATE", "playback_sessions")
    .execute(db)
    .await
    .context("failed to play a Media File on a TV")?;
    Ok(started.rows_affected() > 0)
}

/// Saves where the TV is in the Media File, and returns what that changed. None when the TV no
/// longer holds the session, or no longer plays that file.
pub(super) async fn save_report(
    db: &Pool,
    user_id: UserId,
    tv_screen_id: ScreenId,
    media_file_id: MediaFileId,
    position: Duration,
    is_paused: bool,
) -> anyhow::Result<Option<ReportChanges>> {
    sqlx::query_as!(
        ReportChanges,
        r#"
        UPDATE playback_sessions
        SET position = make_interval(secs => $4), is_paused = $5, position_updated_at = now()
        WHERE user_id = $1 AND screen_id = $2 AND media_file_id = $3
        RETURNING old.position <> new.position AS "has_moved!",
            old.is_paused <> new.is_paused AS "has_paused_or_resumed!"
        "#,
        user_id as UserId,
        tv_screen_id as ScreenId,
        media_file_id as MediaFileId,
        position.as_secs_f64(),
        is_paused,
    )
    .with_operation("UPDATE", "playback_sessions")
    .fetch_optional(db)
    .await
    .context("failed to save what a TV reported")
}

/// Has the TV play the Media File with this Audio Track. Returns false when it no longer plays that
/// file, as the next functions do.
pub(super) async fn save_audio_track(
    db: &Pool,
    user_id: UserId,
    tv: &SavedTv,
    track_id: TrackId,
) -> anyhow::Result<bool> {
    let saved = sqlx::query!(
        r#"
        UPDATE playback_sessions
        SET audio_track_id = $4
        WHERE user_id = $1 AND screen_id = $2 AND media_file_id = $3
        "#,
        user_id as UserId,
        tv.screen_id as ScreenId,
        tv.playing.media_file_id as MediaFileId,
        track_id as TrackId,
    )
    .with_operation("UPDATE", "playback_sessions")
    .execute(db)
    .await
    .context("failed to pick a TV's Audio Track")?;
    Ok(saved.rows_affected() > 0)
}

/// Has the TV play the Media File with this Text Track, or without subtitles.
pub(super) async fn save_text_track(
    db: &Pool,
    user_id: UserId,
    tv: &SavedTv,
    track_id: Option<TrackId>,
) -> anyhow::Result<bool> {
    let saved = sqlx::query!(
        r#"
        UPDATE playback_sessions
        SET text_track_id = $4
        WHERE user_id = $1 AND screen_id = $2 AND media_file_id = $3
        "#,
        user_id as UserId,
        tv.screen_id as ScreenId,
        tv.playing.media_file_id as MediaFileId,
        track_id as Option<TrackId>,
    )
    .with_operation("UPDATE", "playback_sessions")
    .execute(db)
    .await
    .context("failed to pick a TV's Text Track")?;
    Ok(saved.rows_affected() > 0)
}

/// Has the TV play the Media File in this Quality, or in Auto.
pub(super) async fn save_quality(
    db: &Pool,
    user_id: UserId,
    tv: &SavedTv,
    quality: Option<&str>,
) -> anyhow::Result<bool> {
    let saved = sqlx::query!(
        r#"
        UPDATE playback_sessions
        SET quality = $4
        WHERE user_id = $1 AND screen_id = $2 AND media_file_id = $3
        "#,
        user_id as UserId,
        tv.screen_id as ScreenId,
        tv.playing.media_file_id as MediaFileId,
        quality,
    )
    .with_operation("UPDATE", "playback_sessions")
    .execute(db)
    .await
    .context("failed to pick a TV's Quality")?;
    Ok(saved.rows_affected() > 0)
}

/// Ends the User's Playback Session on the TV. With `ended_media_file_id`, only while it still plays
/// that one. Returns whether it did.
pub(super) async fn end_session(
    db: &Pool,
    user_id: UserId,
    tv_screen_id: ScreenId,
    ended_media_file_id: Option<MediaFileId>,
) -> anyhow::Result<bool> {
    let ended = sqlx::query!(
        r#"
        DELETE FROM playback_sessions
        WHERE user_id = $1 AND screen_id = $2 AND ($3::uuid IS NULL OR media_file_id = $3)
        "#,
        user_id as UserId,
        tv_screen_id as ScreenId,
        ended_media_file_id as Option<MediaFileId>,
    )
    .with_operation("DELETE", "playback_sessions")
    .execute(db)
    .await
    .context("failed to end a User's Playback Session")?;
    Ok(ended.rows_affected() > 0)
}
