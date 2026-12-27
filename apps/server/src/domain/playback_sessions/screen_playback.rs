//! What the User's Screen plays, as the Remote shows it.

use serde::Serialize;
use utoipa::ToSchema;

use super::screen_connection::ShownPlayback;
use crate::{
    db::Pool,
    domain::{
        accounts::preferences::Locale,
        contents::Image,
        library::{media_files::MediaFileId, tracks::TrackId},
        playback::{
            self, AudioTrackChoice, PlaybackContent, PlaybackMedia, PlaybackPart, QualityChoice,
            TrackChoice,
        },
    },
};

/// What a Screen plays, with its texts in the User's Locale.
#[derive(Clone, Debug, PartialEq, Serialize, ToSchema)]
pub struct ScreenPlayback {
    pub content: PlaybackContent,
    /// The Media it holds, in watching order: two for a file of two Episodes
    pub media: Vec<PlaybackMedia>,
    pub media_file_id: MediaFileId,
    /// The Parts to name in its title, in watching order: none when it holds the whole of its Media
    pub parts: Vec<PlaybackPart>,
    /// The picture of its first Media, else its Content's backdrop
    #[schema(required = true)]
    pub image: Option<Image>,
    pub duration_seconds: f64,
    /// Where the Screen is in the Media File at the time of the answer: it goes on from there unless
    /// it's paused
    pub position_seconds: f64,
    pub is_paused: bool,
    pub audio_tracks: Vec<AudioTrackChoice>,
    /// The one playing, or null for a video without sound
    #[schema(required = true)]
    pub audio_track_id: Option<TrackId>,
    pub text_tracks: Vec<TrackChoice>,
    /// The one picked, or null when subtitles are off: the Forced Text Track of the Audio Track playing
    /// then shows, if it has one
    #[schema(required = true)]
    pub text_track_id: Option<TrackId>,
    /// Those that the User can pick on this Screen: none when they can't pick one, as on a phone
    pub qualities: Vec<QualityChoice>,
    /// The name of the one the User picked, or null for Auto
    #[schema(required = true)]
    pub quality: Option<String>,
}

/// Returns what the Screen plays, with its titles, or None when its Media File is gone, or no longer
/// holds a Media.
pub(super) async fn describe(
    db: &Pool,
    locale: Locale,
    shown: ShownPlayback,
) -> anyhow::Result<Option<ScreenPlayback>> {
    let ShownPlayback {
        snapshot,
        audio_tracks,
        text_tracks,
        qualities,
    } = shown;
    let media_file = playback::get_media_file_to_play(db, snapshot.media_file_id, locale).await?;

    Ok(media_file.map(|media_file| ScreenPlayback {
        content: media_file.content,
        media: media_file.media,
        media_file_id: media_file.media_file_id,
        parts: media_file.parts,
        image: media_file.image,
        duration_seconds: media_file.duration.as_secs_f64(),
        position_seconds: snapshot.position.min(media_file.duration).as_secs_f64(),
        is_paused: snapshot.is_paused,
        audio_tracks,
        audio_track_id: snapshot.tracks.audio_track_id,
        text_tracks,
        text_track_id: snapshot.tracks.text_track_id,
        qualities,
        quality: snapshot.quality,
    }))
}
