//! What a TV plays: how the Remote and the TV show it, and how the server has it play something
//! else.

use std::time::Duration;

use serde::Serialize;
use utoipa::ToSchema;

use super::store::{self, SavedSession, SavedTv};
use crate::{
    AppContext,
    db::Pool,
    domain::{
        accounts::users::{CurrentUser, UserId},
        contents::Image,
        library::{media_files::MediaFileId, tracks::TrackId},
        playback::{
            self, LastPlaying, PlaybackContent, PlaybackMedia, PlaybackPart, QualityChoice,
            TrackChoice,
        },
    },
};

/// What a TV plays, with its texts in the User's Locale.
#[derive(Clone, Debug, PartialEq, Serialize, ToSchema)]
pub struct TvPlayback {
    /// As Google Cast names it, such as Living Room
    pub tv_name: String,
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
    /// Where the TV is in the Media File at the time of the answer: it goes on from there unless
    /// it's paused
    pub position_seconds: f64,
    pub is_paused: bool,
    /// In the master playlist's order
    pub audio_tracks: Vec<TrackChoice>,
    /// The one playing, or null for a video without sound
    #[schema(required = true)]
    pub audio_track_id: Option<TrackId>,
    /// In the master playlist's order
    pub text_tracks: Vec<TrackChoice>,
    /// The one showing, or null without subtitles
    #[schema(required = true)]
    pub text_track_id: Option<TrackId>,
    /// The best first
    pub qualities: Vec<QualityChoice>,
    /// The name of the one the User picked, or null for Auto, as when this Media File lacks it
    #[schema(required = true)]
    pub quality: Option<String>,
}

/// What became of having a TV play a Media File.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StartOutcome {
    /// Announce the change
    Started,
    /// There's no such video, or it holds no Media: the TV goes on with what it plays
    NotAvailable,
    /// The TV no longer holds the User's Playback Session, or plays something else
    SessionLost,
}

/// Returns the TV the User is on, or None: their Playback Session plays in a Player, or on a TV that
/// lost its connection.
pub(super) async fn read_connected_tv(
    context: &AppContext,
    user_id: UserId,
) -> anyhow::Result<Option<SavedTv>> {
    Ok(match store::read_session(&context.db, user_id).await? {
        Some(SavedSession::Tv(tv)) if context.connected_tvs.is_connected(user_id, tv.screen_id) => {
            Some(tv)
        }
        _ => None,
    })
}

/// Returns what the TV plays, or None when its Media File is gone, or no longer holds a Media.
pub(super) async fn describe(
    db: &Pool,
    user: &CurrentUser,
    tv: SavedTv,
) -> anyhow::Result<Option<TvPlayback>> {
    let playing = tv.playing;
    let media_file =
        playback::get_media_file_to_play(db, playing.media_file_id, user.preferences.locale)
            .await?;
    let choices =
        playback::get_stream_choices(db, playing.media_file_id, &user.preferences).await?;
    let (Some(media_file), Some(choices)) = (media_file, choices) else {
        return Ok(None);
    };

    // Prefer SDH may have changed since this Text Track was saved
    let text_track_id = playing
        .tracks
        .text_track_id
        .and_then(|track_id| choices.text_track_choice(track_id));
    let quality = playing.quality.filter(|name| choices.has_quality(name));
    Ok(Some(TvPlayback {
        tv_name: tv.tv_name,
        content: media_file.content,
        media: media_file.media,
        media_file_id: media_file.media_file_id,
        parts: media_file.parts,
        image: media_file.image,
        duration_seconds: media_file.duration.as_secs_f64(),
        position_seconds: playing.position.min(media_file.duration).as_secs_f64(),
        is_paused: playing.is_paused,
        audio_tracks: choices.audio_tracks,
        audio_track_id: playing.tracks.audio_track_id,
        text_tracks: choices.text_tracks,
        text_track_id,
        qualities: choices.qualities,
        quality,
    }))
}

/// Has the TV play this Media File from the position. After one of the same Content, it goes on in the
/// same languages, else it starts on the User's preferred tracks.
///
/// With `ended_media_file_id`, it only follows that one.
pub(super) async fn start(
    db: &Pool,
    user: &CurrentUser,
    tv: &SavedTv,
    ended_media_file_id: Option<MediaFileId>,
    media_file_id: MediaFileId,
    position: Duration,
) -> anyhow::Result<StartOutcome> {
    let last = LastPlaying {
        media_file_id: tv.playing.media_file_id,
        tracks: tv.playing.tracks,
    };
    let Some(tracks) = playback::choose_tracks(db, media_file_id, &user.preferences, last).await?
    else {
        return Ok(StartOutcome::NotAvailable);
    };

    let has_started = store::start_media_file(
        db,
        user.id,
        tv,
        ended_media_file_id,
        media_file_id,
        position,
        tracks,
    )
    .await?;
    Ok(if has_started {
        StartOutcome::Started
    } else {
        StartOutcome::SessionLost
    })
}
