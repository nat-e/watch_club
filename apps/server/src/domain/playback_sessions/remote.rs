//! The Remote: how a User controls what their Screen plays, from any of their devices.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{
    AppContext,
    domain::{
        accounts::users::CurrentUser,
        contents::Image,
        library::{media_files::MediaFileId, tracks::TrackId},
        playback::{self, PlaybackMedia, PlaybackPart, PlayingTracks},
    },
    utils::time::{
        deserialize_optional_seconds, deserialize_seconds, serialize_optional_seconds,
        serialize_seconds,
    },
};

/// How many Media Files Up next lists
const MAX_UP_NEXT_ITEMS: usize = 10;

/// What a Screen has to do. It does it by itself, then says what it shows.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScreenCommand {
    /// Plays a Media File: an item of Up next, a Play on another Screen, or a cast
    Open {
        media_file_id: MediaFileId,
        /// Null for where the User stopped in it, and 0 for its beginning, as an item of Up next starts
        #[serde(
            rename = "position_seconds",
            deserialize_with = "deserialize_optional_seconds",
            serialize_with = "serialize_optional_seconds"
        )]
        #[schema(value_type = Option<f64>, required = true, minimum = 0)]
        position: Option<Duration>,
        /// Null for those in the languages playing now, in the same Content, else the preferred ones
        #[schema(required = true)]
        tracks: Option<PlayingTracks>,
        /// Null to keep the one picked on the Screen, if any
        #[schema(required = true)]
        quality: Option<String>,
        is_paused: bool,
    },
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
    /// Stops for good: the Screen can't come back until the User plays on it again
    Stop,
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

/// The User has no connected Screen, so a command of the Remote does nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the User has no connected Screen")]
pub struct NoScreen;

/// Has the User's Screen follow the command.
pub fn control_screen(
    context: &AppContext,
    user: &CurrentUser,
    command: ScreenCommand,
) -> Result<(), NoScreen> {
    context.screens.send_command(user.id, command)
}

/// Returns the Media Files that play next on the User's Screen, or none without one.
#[tracing::instrument(skip_all)]
pub async fn list_up_next(
    context: &AppContext,
    user: &CurrentUser,
) -> anyhow::Result<Vec<UpNextItem>> {
    let Some((_, shown)) = context.screens.active_screen(user.id) else {
        return Ok(Vec::new());
    };

    let next_media_files = playback::list_next_media_files(
        &context.db,
        shown.snapshot.media_file_id,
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
