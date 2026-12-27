//! What a connected Screen plays: how the Remote and the TV show it, and how the server has a TV play
//! something else.

use std::time::Duration;

use serde::Serialize;
use utoipa::ToSchema;

use super::{
    ScreenId,
    store::{self, NowPlaying, SavedSession, SavedTv},
};
use crate::{
    AppContext,
    db::Pool,
    domain::{
        accounts::users::{CurrentUser, UserId},
        contents::Image,
        library::{media_files::MediaFileId, tracks::TrackId},
        playback::{
            self, AudioTrackChoice, LastPlaying, PlaybackContent, PlaybackMedia, PlaybackPart,
            QualityChoice, TrackChoice,
        },
    },
};

/// What a TV, or a Player in a browser, plays, with its texts in the User's Locale.
#[derive(Clone, Debug, PartialEq, Serialize, ToSchema)]
pub struct ScreenPlayback {
    /// The TV as Google Cast names it, such as Living Room, or the browser, such as Chrome on Mac
    pub screen_name: String,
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
    /// In the master playlist's order
    pub audio_tracks: Vec<AudioTrackChoice>,
    /// The one playing, or null for a video without sound
    #[schema(required = true)]
    pub audio_track_id: Option<TrackId>,
    /// In the master playlist's order
    pub text_tracks: Vec<TrackChoice>,
    /// The one picked, or null when subtitles are off: the Forced Text Track of the Audio Track playing
    /// then shows, if it has one
    #[schema(required = true)]
    pub text_track_id: Option<TrackId>,
    /// Those that a TV plays, the best first. The User can't pick one for a Player
    pub qualities: Vec<QualityChoice>,
    /// The name of the one the User picked, or null for Auto, as when this Media File lacks it
    #[schema(required = true)]
    pub quality: Option<String>,
}

/// The Screen that the User's Remote controls, with what it plays.
pub(super) enum ControlledScreen {
    Tv(SavedTv),
    Player(ConnectedPlayer),
}

/// A connected Player in a browser, with what it plays.
pub(super) struct ConnectedPlayer {
    pub(super) screen_id: ScreenId,
    pub(super) screen_name: String,
    pub(super) playing: NowPlaying,
}

impl ControlledScreen {
    /// Returns the Media File that the Screen plays.
    pub(super) const fn media_file_id(&self) -> MediaFileId {
        match self {
            Self::Tv(tv) => tv.playing.media_file_id,
            Self::Player(player) => player.playing.media_file_id,
        }
    }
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
    Ok(match read_controlled_screen(context, user_id).await? {
        Some(ControlledScreen::Tv(tv)) => Some(tv),
        _ => None,
    })
}

/// Returns the Screen that the User's Remote controls, or None: they have no Playback Session, or it
/// plays on a Screen that isn't connected, as in the mobile app.
pub(super) async fn read_controlled_screen(
    context: &AppContext,
    user_id: UserId,
) -> anyhow::Result<Option<ControlledScreen>> {
    let session = store::read_session(&context.db, user_id).await?;
    Ok(session.and_then(|session| controlled_screen(context, user_id, session)))
}

/// Returns the Screen of this Playback Session as the Remote controls it, or None while it isn't
/// connected.
pub(super) fn controlled_screen(
    context: &AppContext,
    user_id: UserId,
    session: SavedSession,
) -> Option<ControlledScreen> {
    let screens = &context.connected_screens;
    match session {
        SavedSession::Tv(tv) => screens
            .is_tv_connected(user_id, tv.screen_id)
            .then_some(ControlledScreen::Tv(tv)),
        SavedSession::Player(screen_id) => {
            let report = screens.last_player_report(user_id, screen_id)?;
            let shown = report.shown;
            let played_since = if shown.is_paused {
                Duration::ZERO
            } else {
                report.reported_at.elapsed()
            };
            Some(ControlledScreen::Player(ConnectedPlayer {
                screen_id,
                screen_name: report.screen_name,
                playing: NowPlaying {
                    media_file_id: shown.media_file_id,
                    tracks: shown.tracks.unwrap_or_default(),
                    quality: shown.quality,
                    position: shown.position.saturating_add(played_since),
                    is_paused: shown.is_paused,
                },
            }))
        }
    }
}

/// Returns what the Screen of this name plays, or None when its Media File is gone, or no longer holds
/// a Media.
pub(super) async fn describe(
    db: &Pool,
    user: &CurrentUser,
    screen_name: String,
    playing: NowPlaying,
) -> anyhow::Result<Option<ScreenPlayback>> {
    let media_file =
        playback::get_media_file_to_play(db, playing.media_file_id, user.preferences.locale)
            .await?;
    let choices =
        playback::get_stream_choices(db, playing.media_file_id, &user.preferences).await?;
    let (Some(media_file), Some(choices)) = (media_file, choices) else {
        return Ok(None);
    };

    // Prefer SDH may have changed since this Text Track was saved. A Forced Text Track, which an older
    // app can report, reads as off
    let text_track_id = playing
        .tracks
        .text_track_id
        .and_then(|track_id| choices.text_track_choice(track_id));
    let quality = playing.quality.filter(|name| choices.has_quality(name));
    Ok(Some(ScreenPlayback {
        screen_name,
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
pub(super) async fn start_on_tv(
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
