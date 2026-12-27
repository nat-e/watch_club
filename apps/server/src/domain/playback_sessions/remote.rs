//! The Remote: how a User controls what their TV, or their Player in a browser, plays, from any of
//! their devices.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::{
    announce_change,
    connected_screens::TvSignal,
    screen_playback::{self, ConnectedPlayer, ControlledScreen, StartOutcome},
    store::{self, SavedTv},
};
use crate::{
    AppContext,
    domain::{
        accounts::users::CurrentUser,
        contents::Image,
        library::{media_files::MediaFileId, tracks::TrackId},
        playback::{self, PlaybackMedia, PlaybackPart, StreamChoices},
    },
    utils::time::{deserialize_seconds, serialize_seconds},
};

/// How many Media Files Up next lists
const MAX_UP_NEXT_ITEMS: usize = 10;

/// What a User does on the Remote. Play, Pause and Seek go to the Screen, which reports what it did.
/// The others change what a TV plays, while a Player follows them all by itself, but the last two,
/// which are only for a TV.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RemoteCommand {
    Play,
    Pause,
    Seek {
        /// From the beginning of the Media File
        #[serde(
            rename = "position_seconds",
            deserialize_with = "deserialize_seconds",
            serialize_with = "serialize_seconds"
        )]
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

/// A Media File that plays next on the Screen, with its texts in the User's Locale.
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
pub enum ControlScreenError {
    /// The User's Playback Session plays on no connected Screen, or it moved on to something else
    /// meanwhile
    #[error("the User's Playback Session doesn't play on a connected Screen")]
    NoScreen,
    /// There's no such Media File, the one playing has no such track or Quality, or the command isn't
    /// for this Screen
    #[error("the Screen can't do this")]
    NotAvailable,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// Has the User's Screen follow the command: the TV they're on, or their connected Player.
#[tracing::instrument(skip_all)]
pub async fn control_screen(
    context: &AppContext,
    user: &CurrentUser,
    command: RemoteCommand,
) -> Result<(), ControlScreenError> {
    match screen_playback::read_controlled_screen(context, user.id).await? {
        Some(ControlledScreen::Tv(tv)) => control_tv(context, user, &tv, command).await,
        Some(ControlledScreen::Player(player)) => {
            control_player(context, user, &player, command).await
        }
        None => Err(ControlScreenError::NoScreen),
    }
}

/// Hands the command to the Player, once it's sure that the Player can follow it.
async fn control_player(
    context: &AppContext,
    user: &CurrentUser,
    player: &ConnectedPlayer,
    command: RemoteCommand,
) -> Result<(), ControlScreenError> {
    let playing_id = player.playing.media_file_id;
    let followed = match command {
        RemoteCommand::Play | RemoteCommand::Pause | RemoteCommand::Seek { .. } => command,
        RemoteCommand::PlayMediaFile { media_file_id } => {
            read_choices(context, user, media_file_id).await?;
            command
        }
        RemoteCommand::PickAudio { track_id } => {
            check_audio_track(context, user, playing_id, track_id).await?;
            command
        }
        RemoteCommand::PickSubtitles { track_id } => RemoteCommand::PickSubtitles {
            track_id: read_text_track_choice(context, user, playing_id, track_id).await?,
        },
        RemoteCommand::PickQuality { .. } | RemoteCommand::StopCasting => {
            return Err(ControlScreenError::NotAvailable);
        }
    };

    let is_sent = context
        .connected_screens
        .send_to_player(user.id, player.screen_id, followed);
    if is_sent {
        Ok(())
    } else {
        Err(ControlScreenError::NoScreen)
    }
}

/// Returns the tracks and the Qualities of a Media File, or an error when it can't play.
async fn read_choices(
    context: &AppContext,
    user: &CurrentUser,
    media_file_id: MediaFileId,
) -> Result<StreamChoices, ControlScreenError> {
    playback::get_stream_choices(&context.db, media_file_id, &user.preferences)
        .await?
        .ok_or(ControlScreenError::NotAvailable)
}

/// Returns an error when the Media File has no such Audio Track.
async fn check_audio_track(
    context: &AppContext,
    user: &CurrentUser,
    media_file_id: MediaFileId,
    track_id: TrackId,
) -> Result<(), ControlScreenError> {
    let choices = read_choices(context, user, media_file_id).await?;
    if choices.has_audio_track(track_id) {
        Ok(())
    } else {
        Err(ControlScreenError::NotAvailable)
    }
}

/// Returns the Text Track Choice of the Media File that shows for the one picked, or an error without
/// one: a Remote that hasn't followed a change of Prefer SDH yet picks from the old choices. None
/// turns subtitles off, as does a Forced Text Track, which an older app can still offer.
async fn read_text_track_choice(
    context: &AppContext,
    user: &CurrentUser,
    media_file_id: MediaFileId,
    picked: Option<TrackId>,
) -> Result<Option<TrackId>, ControlScreenError> {
    let Some(track_id) = picked else {
        return Ok(None);
    };
    let choices = read_choices(context, user, media_file_id).await?;
    if choices.is_forced_text_track(track_id) {
        return Ok(None);
    }
    let choice = choices
        .text_track_choice(track_id)
        .ok_or(ControlScreenError::NotAvailable)?;
    Ok(Some(choice))
}

/// Has the TV follow the command.
async fn control_tv(
    context: &AppContext,
    user: &CurrentUser,
    tv: &SavedTv,
    command: RemoteCommand,
) -> Result<(), ControlScreenError> {
    let db = &context.db;
    let playing_id = tv.playing.media_file_id;

    let has_changed = match command {
        // The TV does these by itself, and reports what it did
        RemoteCommand::Play => return send_to_tv(context, user, tv, TvSignal::Play),
        RemoteCommand::Pause => return send_to_tv(context, user, tv, TvSignal::Pause),
        RemoteCommand::Seek { position } => {
            return send_to_tv(context, user, tv, TvSignal::Seek { position });
        }

        RemoteCommand::PlayMediaFile { media_file_id } => {
            match screen_playback::start_on_tv(db, user, tv, None, media_file_id, Duration::ZERO)
                .await?
            {
                StartOutcome::Started => true,
                StartOutcome::NotAvailable => return Err(ControlScreenError::NotAvailable),
                StartOutcome::SessionLost => false,
            }
        }
        RemoteCommand::PickAudio { track_id } => {
            check_audio_track(context, user, playing_id, track_id).await?;
            store::save_audio_track(db, user.id, tv, track_id).await?
        }
        RemoteCommand::PickSubtitles { track_id } => {
            let choice = read_text_track_choice(context, user, playing_id, track_id).await?;
            store::save_text_track(db, user.id, tv, choice).await?
        }
        RemoteCommand::PickQuality { quality } => {
            if let Some(name) = &quality
                && !read_choices(context, user, playing_id)
                    .await?
                    .has_quality(name)
            {
                return Err(ControlScreenError::NotAvailable);
            }
            store::save_quality(db, user.id, tv, quality.as_deref()).await?
        }
        RemoteCommand::StopCasting => store::end_session(db, user.id, tv.screen_id, None).await?,
    };

    // The TV lost the session, or what it played ended meanwhile
    if !has_changed {
        return Err(ControlScreenError::NoScreen);
    }
    announce_change(context, user.id);
    Ok(())
}

/// Sends the User's TV something it does by itself.
fn send_to_tv(
    context: &AppContext,
    user: &CurrentUser,
    tv: &SavedTv,
    signal: TvSignal,
) -> Result<(), ControlScreenError> {
    let is_sent = context
        .connected_screens
        .send_to_tv(user.id, tv.screen_id, signal);
    if is_sent {
        Ok(())
    } else {
        Err(ControlScreenError::NoScreen)
    }
}

/// Returns the Media Files that play next on the Screen that the Remote controls, or none without
/// one.
#[tracing::instrument(skip_all)]
pub async fn list_up_next(
    context: &AppContext,
    user: &CurrentUser,
) -> anyhow::Result<Vec<UpNextItem>> {
    let Some(screen) = screen_playback::read_controlled_screen(context, user.id).await? else {
        return Ok(Vec::new());
    };

    let next_media_files = playback::list_next_media_files(
        &context.db,
        screen.media_file_id(),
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
