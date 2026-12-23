//! The tracks and Qualities that a TV offers of a Media File, and the tracks the server starts it
//! with. A Player reads both in its master playlist, while the server chooses for a TV.

use serde::Serialize;
use utoipa::ToSchema;

use super::{
    qualities,
    tracks::{self, PlayerTrack, PlayingTracks},
};
use crate::{
    db::Pool,
    domain::{
        accounts::preferences::UserPreferences,
        library::{
            media_files::{self, MediaFileId},
            tracks::TrackId,
        },
    },
};

/// The tracks and Qualities of a Media File that a TV can play, in the order of its master
/// playlist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamChoices {
    pub audio_tracks: Vec<TrackChoice>,
    pub text_tracks: Vec<TrackChoice>,
    /// The User's Preferred Audio Track and Preferred Text Track among them
    pub preferred_tracks: PlayingTracks,
    /// The best first
    pub qualities: Vec<QualityChoice>,
}

/// A track that the User can pick.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct TrackChoice {
    pub id: TrackId,
    /// Its name in the User's Locale, such as "French (forced)", which its master playlist gives it
    pub name: String,
}

/// A Quality that the User can pick.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct QualityChoice {
    /// `original`, or a height such as `720p`
    pub name: String,
    pub height: i32,
}

impl From<PlayerTrack> for TrackChoice {
    fn from(track: PlayerTrack) -> Self {
        Self {
            id: track.id,
            name: track.name,
        }
    }
}

impl StreamChoices {
    /// Returns whether the Media File has this Audio Track.
    pub fn has_audio_track(&self, track_id: TrackId) -> bool {
        self.audio_tracks.iter().any(|track| track.id == track_id)
    }

    /// Returns whether the Media File has this Text Track Choice.
    pub fn has_text_track(&self, track_id: TrackId) -> bool {
        self.text_tracks.iter().any(|track| track.id == track_id)
    }

    /// Returns whether TVs are offered a Quality of this name.
    pub fn has_quality(&self, name: &str) -> bool {
        self.qualities.iter().any(|quality| quality.name == name)
    }
}

/// The Media File that played before another one, with its tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LastPlaying {
    pub media_file_id: MediaFileId,
    pub tracks: PlayingTracks,
}

/// Returns the tracks and Qualities of the Media File that a TV can play, or None when there's no
/// such video.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn get_stream_choices(
    db: &Pool,
    media_file_id: MediaFileId,
    preferences: &UserPreferences,
) -> anyhow::Result<Option<StreamChoices>> {
    let Some(video) = media_files::get_video(db, media_file_id).await? else {
        return Ok(None);
    };
    let tracks = tracks::player_tracks(&video, preferences);
    let qualities = qualities::qualities_for_tv(&video);

    Ok(Some(StreamChoices {
        audio_tracks: tracks.audio.into_iter().map(TrackChoice::from).collect(),
        text_tracks: tracks
            .subtitles
            .into_iter()
            .map(TrackChoice::from)
            .collect(),
        preferred_tracks: tracks.preferred,
        qualities: qualities
            .into_iter()
            .map(|quality| QualityChoice {
                name: quality.name.to_string(),
                height: quality.height,
            })
            .collect(),
    }))
}

/// Returns the tracks the Media File starts with: the User's preferred ones or, after another Media
/// File of the same Content, those in the languages it played. None when there's no such video.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn choose_tracks(
    db: &Pool,
    media_file_id: MediaFileId,
    preferences: &UserPreferences,
    last_of_content: Option<LastPlaying>,
) -> anyhow::Result<Option<PlayingTracks>> {
    let Some(video) = media_files::get_video(db, media_file_id).await? else {
        return Ok(None);
    };
    let last_of_content = match last_of_content {
        Some(last) => media_files::get_video(db, last.media_file_id)
            .await?
            .map(|last_video| (last_video, last.tracks)),
        None => None,
    };

    Ok(Some(match last_of_content {
        Some((last_video, last_tracks)) => {
            tracks::tracks_after(&last_video, last_tracks, &video, preferences)
        }
        None => tracks::preferred_tracks(&video, preferences),
    }))
}
