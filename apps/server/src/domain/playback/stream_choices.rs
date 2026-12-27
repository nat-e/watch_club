//! The tracks and Qualities of a Media File that the User can pick, and the tracks that it starts with.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::{
    qualities::Quality,
    tracks::{self, PlayerTrack, PlayerTracks, PlayingTracks},
};
use crate::{
    db::Transaction,
    domain::{
        accounts::preferences::UserPreferences,
        library::{
            media_files::{self, MediaFileId, SavedVideo},
            tracks::{Definition, TrackId},
        },
    },
};

/// The tracks of a Media File that the User can pick, in the order of its master playlist.
pub(super) struct TrackChoices {
    pub(super) audio: Vec<AudioTrackChoice>,
    /// Its Text Track Choices
    pub(super) text: Vec<TrackChoice>,
}

/// An Audio Track that the User can pick.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct AudioTrackChoice {
    pub id: TrackId,
    /// Its name in the User's Locale, such as "French (VFQ)", which its master playlist gives it
    pub name: String,
    /// The Forced Text Track that shows with it while subtitles are off, which no menu offers
    #[schema(required = true)]
    pub forced_text_track: Option<TrackChoice>,
}

/// A track that the User can pick, or the Forced Text Track of an `AudioTrackChoice`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct TrackChoice {
    pub id: TrackId,
    /// Its name in the User's Locale, such as "English (SDH)", which its master playlist gives it
    pub name: String,
}

/// A Quality that the User can pick.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct QualityChoice {
    /// `original`, or the size it's re-encoded in, such as `720p`
    pub name: String,
    /// How sharp it is, which the apps show beside the Original, or null from a page of the web app
    /// opened before the server gave it
    #[serde(default)]
    #[schema(required = true)]
    pub definition: Option<Definition>,
    /// The usual height of its Definition, such as 1080 for 1920 × 812 pictures. Only for the apps up to
    /// 0.2.1, which show it beside the Original
    pub height: i32,
}

impl From<&Quality> for QualityChoice {
    fn from(quality: &Quality) -> Self {
        let (_, usual_height) = quality.definition.usual_size();
        Self {
            name: quality.name.to_string(),
            definition: Some(quality.definition),
            height: usual_height,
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
        let PlayerTracks {
            audio,
            subtitles,
            forced_subtitles,
        } = tracks::player_tracks(video, preferences);
        let forced: Vec<TrackChoice> = forced_subtitles
            .into_iter()
            .map(TrackChoice::from)
            .collect();

        Self {
            audio: audio
                .into_iter()
                .map(|audio| AudioTrackChoice {
                    id: audio.track.id,
                    name: audio.track.name,
                    forced_text_track: forced
                        .iter()
                        .find(|forced| Some(forced.id) == audio.forced_text_track_id)
                        .cloned(),
                })
                .collect(),
            text: subtitles.into_iter().map(TrackChoice::from).collect(),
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
    snapshot: &mut Transaction,
    video: &SavedVideo,
    preferences: &UserPreferences,
    last: Option<LastPlaying>,
) -> anyhow::Result<PlayingTracks> {
    let Some(last) = last else {
        return Ok(tracks::preferred_tracks(video, preferences));
    };
    if last.media_file_id == video.version.media_file_id {
        return Ok(tracks::tracks_after(video, last.tracks, video, preferences));
    }
    // Two Unmatched files have no Content in common
    if video.content_id.is_none() {
        return Ok(tracks::preferred_tracks(video, preferences));
    }

    let last_of_content = media_files::get_video_in(snapshot, last.media_file_id)
        .await?
        .filter(|last_video| last_video.content_id == video.content_id);
    Ok(match last_of_content {
        Some(last_video) => tracks::tracks_after(&last_video, last.tracks, video, preferences),
        None => tracks::preferred_tracks(video, preferences),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    // Its Screen would show nowhere otherwise, until the User reloads the page
    #[test]
    fn reads_the_qualities_of_a_page_opened_before_the_server_gave_their_definition() {
        let quality: QualityChoice =
            serde_json::from_value(json!({"name": "original", "height": 812})).unwrap();

        assert_eq!(quality.definition, None);
    }
}
