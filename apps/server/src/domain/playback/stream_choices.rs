//! The tracks and Qualities of a Media File that the User can pick, and the tracks that it starts with.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::{
    qualities::Quality,
    tracks::{self, PlayerTrack, PlayingTracks},
};
use crate::{
    db::Pool,
    domain::{
        accounts::preferences::UserPreferences,
        library::{
            media_files::{self, MediaFileId, SavedVideo},
            tracks::TrackId,
        },
    },
};

/// The tracks of a Media File that the User can pick, in the order of its master playlist.
pub(super) struct TrackChoices {
    pub(super) audio: Vec<TrackChoice>,
    /// Its Text Track Choices
    pub(super) text: Vec<TrackChoice>,
}

/// A track that the User can pick.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct TrackChoice {
    pub id: TrackId,
    /// Its name in the User's Locale, such as "French (forced)", which its master playlist gives it
    pub name: String,
}

/// A Quality that the User can pick.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct QualityChoice {
    /// `original`, or a height such as `720p`
    pub name: String,
    pub height: i32,
}

impl From<&Quality> for QualityChoice {
    fn from(quality: &Quality) -> Self {
        Self {
            name: quality.name.to_string(),
            height: quality.height,
        }
    }
}

impl From<PlayerTrack> for TrackChoice {
    fn from(track: PlayerTrack) -> Self {
        Self {
            id: track.id,
            name: track.name,
        }
    }
}

impl TrackChoices {
    pub(super) fn new(video: &SavedVideo, preferences: &UserPreferences) -> Self {
        let tracks = tracks::player_tracks(video, preferences);
        Self {
            audio: tracks.audio.into_iter().map(TrackChoice::from).collect(),
            text: tracks
                .subtitles
                .into_iter()
                .map(TrackChoice::from)
                .collect(),
        }
    }
}

/// The Media File that played before another one, with its tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, ToSchema)]
pub struct LastPlaying {
    pub media_file_id: MediaFileId,
    /// The ones it played last, which the User may have picked
    pub tracks: PlayingTracks,
}

/// Returns the tracks that a Screen starts the video with: those that the last Media File played, or in
/// their languages, when both are of the same Content, else the User's preferred ones.
pub(super) async fn choose_starting_tracks(
    db: &Pool,
    video: &SavedVideo,
    preferences: &UserPreferences,
    last: Option<LastPlaying>,
) -> anyhow::Result<PlayingTracks> {
    let Some(last) = last else {
        return Ok(tracks::preferred_tracks(video, preferences));
    };
    // Two Unmatched files have no Content in common
    let last_of_content = media_files::get_video(db, last.media_file_id)
        .await?
        .filter(|last_video| {
            last_video.content_id.is_some() && last_video.content_id == video.content_id
        });

    Ok(match last_of_content {
        Some(last_video) => tracks::tracks_after(&last_video, last.tracks, video, preferences),
        None => tracks::preferred_tracks(video, preferences),
    })
}
