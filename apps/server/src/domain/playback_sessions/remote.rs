//! The Remote: how a User controls what their TV plays, from any of their devices.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::{
    announce_change,
    connected_tvs::TvSignal,
    store,
    tv_playback::{self, StartOutcome, read_connected_tv},
};
use crate::{
    AppContext,
    domain::{
        accounts::users::CurrentUser,
        contents::Image,
        library::{media_files::MediaFileId, tracks::TrackId},
        playback::{self, PlaybackMedia, PlaybackPart},
    },
    utils::time::deserialize_seconds,
};

/// How many Media Files Up next lists
const MAX_UP_NEXT_ITEMS: usize = 10;

/// What a User does on the Remote. Play, Pause and Seek go to the TV, which reports what it did. The
/// others change what it plays.
#[derive(Clone, Debug, PartialEq, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RemoteCommand {
    Play,
    Pause,
    Seek {
        /// From the beginning of the Media File
        #[serde(rename = "position_seconds", deserialize_with = "deserialize_seconds")]
        #[schema(value_type = f64, minimum = 0)]
        position: Duration,
    },
    /// Plays an item of Up next, from its beginning
    PlayMediaFile {
        media_file_id: MediaFileId,
    },
    PickAudio {
        track_id: TrackId,
    },
    PickSubtitles {
        /// Null turns subtitles off
        #[schema(required = true)]
        track_id: Option<TrackId>,
    },
    PickQuality {
        /// Null for Auto
        #[schema(required = true)]
        quality: Option<String>,
    },
    StopCasting,
}

/// A Media File that plays next on the TV, with its texts in the User's Locale.
#[derive(Clone, Debug, PartialEq, Serialize, ToSchema)]
pub struct UpNextItem {
    pub media_file_id: MediaFileId,
    /// The Media it holds, in watching order: two for a file of two Episodes
    pub media: Vec<PlaybackMedia>,
    /// The Parts to name in its title, in watching order: none when it holds the whole of its Media
    pub parts: Vec<PlaybackPart>,
    /// The picture of its first Media, else its Content's backdrop
    #[schema(required = true)]
    pub image: Option<Image>,
    pub duration_seconds: f64,
}

/// The reason a command of the Remote does nothing.
#[derive(Debug, thiserror::Error)]
pub enum ControlTvError {
    /// The User isn't on a TV, it lost its connection, or it moved on to something else meanwhile
    #[error("the User's Playback Session doesn't play on a TV")]
    NotOnTv,
    /// There's no such Media File, or the one playing has no such track or Quality
    #[error("the TV can't play this")]
    NotAvailable,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// Has the TV the User is on follow the command.
#[tracing::instrument(skip_all)]
pub async fn control_tv(
    context: &AppContext,
    user: &CurrentUser,
    command: RemoteCommand,
) -> Result<(), ControlTvError> {
    let db = &context.db;
    let tv = read_connected_tv(context, user.id)
        .await?
        .ok_or(ControlTvError::NotOnTv)?;
    let read_choices = async || {
        playback::get_stream_choices(db, tv.playing.media_file_id, &user.preferences)
            .await?
            .ok_or(ControlTvError::NotAvailable)
    };

    let has_changed = match command {
        // The TV does these by itself, and reports what it did
        RemoteCommand::Play => return send_to_tv(context, user, TvSignal::Play),
        RemoteCommand::Pause => return send_to_tv(context, user, TvSignal::Pause),
        RemoteCommand::Seek { position } => {
            return send_to_tv(context, user, TvSignal::Seek { position });
        }

        RemoteCommand::PlayMediaFile { media_file_id } => {
            match tv_playback::start(db, user, &tv, None, media_file_id, Duration::ZERO).await? {
                StartOutcome::Started => true,
                StartOutcome::NotAvailable => return Err(ControlTvError::NotAvailable),
                StartOutcome::SessionLost => false,
            }
        }
        RemoteCommand::PickAudio { track_id } => {
            if !read_choices().await?.has_audio_track(track_id) {
                return Err(ControlTvError::NotAvailable);
            }
            store::save_audio_track(db, user.id, &tv, track_id).await?
        }
        RemoteCommand::PickSubtitles { track_id } => {
            // A Remote that hasn't followed a change of Prefer SDH yet picks from the old choices
            let choice = match track_id {
                Some(track_id) => Some(
                    read_choices()
                        .await?
                        .text_track_choice(track_id)
                        .ok_or(ControlTvError::NotAvailable)?,
                ),
                None => None,
            };
            store::save_text_track(db, user.id, &tv, choice).await?
        }
        RemoteCommand::PickQuality { quality } => {
            if let Some(name) = &quality
                && !read_choices().await?.has_quality(name)
            {
                return Err(ControlTvError::NotAvailable);
            }
            store::save_quality(db, user.id, &tv, quality.as_deref()).await?
        }
        RemoteCommand::StopCasting => store::end_session(db, user.id, tv.screen_id, None).await?,
    };

    // The TV lost the session, or what it played ended meanwhile
    if !has_changed {
        return Err(ControlTvError::NotOnTv);
    }
    announce_change(context, user.id);
    Ok(())
}

/// Sends the User's TV something it does by itself.
fn send_to_tv(
    context: &AppContext,
    user: &CurrentUser,
    signal: TvSignal,
) -> Result<(), ControlTvError> {
    if context.connected_tvs.send(user.id, signal) {
        Ok(())
    } else {
        Err(ControlTvError::NotOnTv)
    }
}

/// Returns the Media Files that play next on the TV, or none when the User isn't on a TV.
#[tracing::instrument(skip_all)]
pub async fn list_up_next(
    context: &AppContext,
    user: &CurrentUser,
) -> anyhow::Result<Vec<UpNextItem>> {
    let Some(tv) = read_connected_tv(context, user.id).await? else {
        return Ok(Vec::new());
    };

    let next_media_files = playback::list_next_media_files(
        &context.db,
        tv.playing.media_file_id,
        user.preferences.locale,
        MAX_UP_NEXT_ITEMS,
    )
    .await?;
    Ok(next_media_files
        .into_iter()
        .map(|next| UpNextItem {
            media_file_id: next.media_file_id,
            media: next.media,
            parts: next.parts,
            image: next.image,
            duration_seconds: next.duration.as_secs_f64(),
        })
        .collect())
}
