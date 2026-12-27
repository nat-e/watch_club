//! The tracks and Qualities of a Media File that the User can pick, and the tracks that it starts with,
//! in a Player as on a TV.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::{
    qualities,
    tracks::{self, PlayerTrack, PlayerTracks, PlayingTracks},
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
    pub audio_tracks: Vec<AudioTrackChoice>,
    pub text_tracks: Vec<TrackChoice>,
    /// The User's Preferred Audio Track and Preferred Text Track among them
    pub preferred_tracks: PlayingTracks,
    /// The best first
    pub qualities: Vec<QualityChoice>,
    /// The Text Track Choice that shows in place of each Text Track, itself included
    text_track_choice_by_track: HashMap<TrackId, TrackId>,
    forced_text_track_ids: HashSet<TrackId>,
}

/// The tracks of a Media File that the User can pick, in the order of its master playlist.
pub(super) struct TrackChoices {
    pub(super) audio: Vec<AudioTrackChoice>,
    /// Its Text Track Choices
    pub(super) text: Vec<TrackChoice>,
}

/// An Audio Track that the User can pick.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct AudioTrackChoice {
    pub id: TrackId,
    /// Its name in the User's Locale, such as "French (VFQ)", which its master playlist gives it
    pub name: String,
    /// The Forced Text Track that shows with it while subtitles are off, which no menu offers. The
    /// master playlist lists these after the Text Track Choices, each once, in the order of the Audio
    /// Tracks
    #[schema(required = true)]
    pub forced_text_track: Option<TrackChoice>,
}

/// A track that the User can pick, or the Forced Text Track of an `AudioTrackChoice`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct TrackChoice {
    pub id: TrackId,
    /// Its name in the User's Locale, such as "English (SDH)", which its master playlist gives it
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

impl TrackChoices {
    fn new(video: &SavedVideo, preferences: &UserPreferences) -> Self {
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

impl StreamChoices {
    /// Returns whether the Media File has this Audio Track.
    pub fn has_audio_track(&self, track_id: TrackId) -> bool {
        self.audio_tracks.iter().any(|track| track.id == track_id)
    }

    /// Returns the Text Track Choice that shows in place of this Text Track, or None without one:
    /// itself when it's one, else the one in the same language, such as the SDH Text Track for a User
    /// who now has Prefer SDH. A Forced Text Track has none.
    pub fn text_track_choice(&self, track_id: TrackId) -> Option<TrackId> {
        self.text_track_choice_by_track.get(&track_id).copied()
    }

    /// Returns whether this is a Forced Text Track, which shows while subtitles are off.
    pub fn is_forced_text_track(&self, track_id: TrackId) -> bool {
        self.forced_text_track_ids.contains(&track_id)
    }

    /// Returns whether TVs are offered a Quality of this name.
    pub fn has_quality(&self, name: &str) -> bool {
        self.qualities.iter().any(|quality| quality.name == name)
    }
}

/// The Media File that played before another one, with its tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, ToSchema)]
pub struct LastPlaying {
    pub media_file_id: MediaFileId,
    /// The ones it played last, which the User may have picked
    pub tracks: PlayingTracks,
}

/// Returns the tracks of the Media File that the User can pick, or None when there's no such video, or
/// when it's Unmatched.
pub(super) async fn list_track_choices(
    db: &Pool,
    media_file_id: MediaFileId,
    preferences: &UserPreferences,
) -> anyhow::Result<Option<TrackChoices>> {
    let video = get_matched_video(db, media_file_id).await?;
    Ok(video.map(|video| TrackChoices::new(&video, preferences)))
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
    let tracks = TrackChoices::new(&video, preferences);
    let qualities = qualities::qualities_for_tv(&video);

    Ok(Some(StreamChoices {
        audio_tracks: tracks.audio,
        text_tracks: tracks.text,
        preferred_tracks: tracks::preferred_tracks(&video, preferences),
        qualities: qualities
            .into_iter()
            .map(|quality| QualityChoice {
                name: quality.name.to_string(),
                height: quality.height,
            })
            .collect(),
        text_track_choice_by_track: tracks::text_track_choice_by_track(&video, preferences),
        forced_text_track_ids: video
            .text_tracks
            .iter()
            .filter(|saved| saved.track.is_forced)
            .map(|saved| saved.id)
            .collect(),
    }))
}

/// Returns the tracks the Media File starts with after another one: those in the languages that one
/// played, when both are of the same Content, else the User's preferred ones. None when there's no such
/// video, or when it's Unmatched.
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
    let tracks = choose_first_tracks(db, &video, preferences, Some(last)).await?;
    Ok(Some(tracks))
}

/// Returns the tracks that a Player or a TV starts the video with: those in the languages that the
/// last Media File played, when both are of the same Content, else the User's preferred ones.
pub(super) async fn choose_first_tracks(
    db: &Pool,
    video: &SavedVideo,
    preferences: &UserPreferences,
    last: Option<LastPlaying>,
) -> anyhow::Result<PlayingTracks> {
    let Some(last) = last else {
        return Ok(tracks::preferred_tracks(video, preferences));
    };
    let last_of_content = get_matched_video(db, last.media_file_id)
        .await?
        .filter(|last_video| last_video.content_id == video.content_id);

    Ok(match last_of_content {
        Some(last_video) => tracks::tracks_after(&last_video, last.tracks, video, preferences),
        None => tracks::preferred_tracks(video, preferences),
    })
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
