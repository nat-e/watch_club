//! The tracks and Qualities that a TV offers of a Media File, and the tracks the server starts it
//! with. A Player reads both in its master playlist, while the server chooses for a TV.

use std::collections::HashMap;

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
            media_files::{self, MediaFileId, SavedVideo},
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
    /// The Text Track Choice that shows in place of each Text Track, itself included
    text_track_choice_by_track: HashMap<TrackId, TrackId>,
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

    /// Returns the Text Track Choice that shows in place of this Text Track, or None without one:
    /// itself when it's one, else the one in the same language, such as the SDH Text Track for a User
    /// who now has Prefer SDH.
    pub fn text_track_choice(&self, track_id: TrackId) -> Option<TrackId> {
        self.text_track_choice_by_track.get(&track_id).copied()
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
/// such video, or when it's Unmatched.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn get_stream_choices(
    db: &Pool,
    media_file_id: MediaFileId,
    preferences: &UserPreferences,
) -> anyhow::Result<Option<StreamChoices>> {
    let Some(video) = get_matched_video(db, media_file_id).await? else {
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
        text_track_choice_by_track: tracks::text_track_choice_by_track(&video, preferences),
    }))
}

/// Returns the tracks the Media File starts with after another one: those in the languages it
/// played, when both are of the same Content, else the User's preferred ones. None when there's no
/// such video, or when it's Unmatched.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn choose_tracks(
    db: &Pool,
    media_file_id: MediaFileId,
    preferences: &UserPreferences,
    last: LastPlaying,
) -> anyhow::Result<Option<PlayingTracks>> {
    let Some(video) = get_matched_video(db, media_file_id).await? else {
        return Ok(None);
    };
    let last_of_content = get_matched_video(db, last.media_file_id)
        .await?
        .filter(|last_video| last_video.content_id == video.content_id);

    Ok(Some(match last_of_content {
        Some(last_video) => tracks::tracks_after(&last_video, last.tracks, &video, preferences),
        None => tracks::preferred_tracks(&video, preferences),
    }))
}

/// Returns the saved video, or None when there's no such video, or when it's Unmatched: it then holds
/// no Media to play.
async fn get_matched_video(
    db: &Pool,
    media_file_id: MediaFileId,
) -> anyhow::Result<Option<SavedVideo>> {
    let video = media_files::get_video(db, media_file_id).await?;
    Ok(video.filter(|video| video.content_id.is_some()))
}
