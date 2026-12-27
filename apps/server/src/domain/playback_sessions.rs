//! Playback Sessions: what a User is watching now, on one Screen at a time: a Player in a browser or
//! on a phone, or a TV.
//!
//! Each Screen drives itself: it plays, pauses and picks tracks, and moves on to the next Media File.
//! This domain says which one has the session, passes on what the Remote asks, and refuses what the
//! others do. It never decides what a Screen shows.
//!
//! - `play` is a User who presses Play. It gives the session to their Screen, unless another one is
//!   connected, which then plays instead.
//! - `open_media_file` and `record_position` are the Screen itself, which moves to another Media File
//!   and says where it is. Both do nothing for a Screen that lost the session.
//! - `ScreenConnection` is the Screen's live connection, which it says what it shows on, and hears the
//!   Remote's commands from. A Screen plays as well without it.
//! - `prepare_cast` lets a TV take over from the Player.
//! - `get_playback_session` and `control_screen` are the Remote's side.
//!
//! `Screens`, in memory, has the active Screen of each User, with what it shows. The Users whose Screen
//! is connected and isn't paused are Watching Now.
//!
//! `playback` knows what a Media File holds, what follows it, and what a position in it means.

mod casting;
mod observability;
mod remote;
mod screen_connection;
mod screen_playback;
mod screens;
mod watching_now;

use std::time::Duration;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

pub use self::{
    casting::{PlayerSnapshot, prepare_cast},
    remote::{NoScreen, ScreenCommand, UpNextItem, control_screen, list_up_next},
    screen_connection::{ScreenConnection, ScreenMessage, ScreenReport, ShownPlayback},
    screen_playback::ScreenPlayback,
    screens::Screens,
    watching_now::{UserWatchingNow, WatchingNowContent, list_watching_now},
};
use crate::{
    AppContext,
    domain::{
        accounts::{
            sessions::SessionId,
            users::{CurrentUser, UserId},
        },
        library::media_files::MediaFileId,
        playback::{self, GetPlaybackError, LastPlaying, MediaFileToOpen, Playback, StartFrom},
    },
};

/// The unique ID of a Screen. A Player's app makes one up and keeps it for as long as it runs, and a
/// cast gives one to its TV.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
pub struct ScreenId(Uuid);

/// An app that plays a User's videos.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Screen {
    pub id: ScreenId,
    pub kind: ScreenKind,
    /// The browser, such as Chrome on Mac, the phone, such as iPhone, or the TV as Google Cast names
    /// it, such as Living Room
    pub name: String,
}

/// What a Screen runs on, which the apps show as an icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ScreenKind {
    Browser,
    Phone,
    /// A Chromecast, or the app on a TV
    Tv,
}

/// What a Screen token seals: the Screen, and the sign-in that it acts for. It lets it do nothing but
/// what a Screen does, and only while the Screen has the User's Playback Session.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScreenTicket {
    pub session_id: SessionId,
    pub screen: Screen,
    /// Whether it's a Chromecast, which can't play every Quality
    pub is_chromecast: bool,
}

/// What a User is watching now, on their connected Screen.
#[derive(Clone, Debug, PartialEq, Serialize, ToSchema)]
pub struct PlaybackSession {
    pub screen: Screen,
    pub playing: ScreenPlayback,
}

/// Where a Media File plays once its User presses Play.
#[derive(Clone, Debug)]
pub enum PlayOutcome {
    /// On the Screen that asked, with what its Screen token seals
    Here(Box<Playback>, ScreenTicket),
    /// On another Screen, which was already connected
    OnActiveScreen,
}

/// The reason the server refuses what a Screen asks: to play another Media File, to save its position
/// or to cast.
#[derive(Debug, thiserror::Error)]
pub enum ScreenError {
    /// There's no such video, or it holds no Media
    #[error("no such video in the Library")]
    NotFound,
    /// Another Screen has the User's Playback Session, or the User stopped this one
    #[error("the User's Playback Session plays on another Screen")]
    PlayingElsewhere,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

impl From<playback::RecordPositionError> for ScreenError {
    fn from(error: playback::RecordPositionError) -> Self {
        match error {
            playback::RecordPositionError::NotFound => Self::NotFound,
            playback::RecordPositionError::Internal(error) => Self::Internal(error),
        }
    }
}

impl From<GetPlaybackError> for ScreenError {
    fn from(error: GetPlaybackError) -> Self {
        match error {
            GetPlaybackError::NotInLibrary => Self::NotFound,
            GetPlaybackError::Internal(error) => Self::Internal(error),
        }
    }
}

/// Plays the Media File as its User presses Play on this Screen: on the other Screen that's connected,
/// if any, which nothing changes on when it already plays it, else here, from where they stopped.
///
/// With `take_over`, it always plays here, and the other Screen stops. When that one plays the same
/// Media File, this one goes on from the same position, with the same tracks.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn play(
    context: &AppContext,
    user: &CurrentUser,
    session_id: SessionId,
    screen: Screen,
    media_file_id: MediaFileId,
    take_over: bool,
) -> Result<PlayOutcome, GetPlaybackError> {
    let AppContext { db, screens, .. } = context;

    if !take_over && screens.is_another_connected(user.id, screen.id) {
        // First, so that a Media File that can't play stops nothing
        if !playback::can_play(db, media_file_id).await? {
            return Err(GetPlaybackError::NotInLibrary);
        }
        if screens.open_on_another(user.id, screen.id, media_file_id) {
            return Ok(PlayOutcome::OnActiveScreen);
        }
    }

    let other_shown = if take_over {
        screens
            .active_screen(user.id)
            .map(|(_, shown)| shown.snapshot)
            .filter(|snapshot| snapshot.media_file_id == media_file_id)
    } else {
        None
    };
    let mut playback = playback::get_playback(
        db,
        user,
        MediaFileToOpen {
            media_file_id,
            start_from: StartFrom::LastPosition,
            last_playing: other_shown.as_ref().map(|snapshot| LastPlaying {
                media_file_id,
                tracks: snapshot.tracks,
            }),
            is_for_chromecast: false,
        },
    )
    .await?;
    if let Some(snapshot) = other_shown {
        playback.start = snapshot.position.min(playback.playing.duration);
    }

    screens.play_on(user.id, screen.clone());
    let ticket = ScreenTicket {
        session_id,
        screen,
        is_chromecast: false,
    };
    Ok(PlayOutcome::Here(Box::new(playback), ticket))
}

/// Returns the Media File as the Screen plays it, as it moves to it by itself: at the end of another
/// one, or once it's told to open it.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn open_media_file(
    context: &AppContext,
    user: &CurrentUser,
    ticket: &ScreenTicket,
    media_file_id: MediaFileId,
    start_from: StartFrom,
    last_playing: Option<LastPlaying>,
) -> Result<Playback, ScreenError> {
    if !context.screens.claim(user.id, &ticket.screen) {
        return Err(ScreenError::PlayingElsewhere);
    }

    let opened = MediaFileToOpen {
        media_file_id,
        start_from,
        last_playing,
        is_for_chromecast: ticket.is_chromecast,
    };
    Ok(playback::get_playback(&context.db, user, opened).await?)
}

/// Saves where the User is in the Media File that the Screen plays, in their Watch Progress. A Screen
/// that they just stopped still can.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn record_position(
    context: &AppContext,
    user_id: UserId,
    ticket: &ScreenTicket,
    media_file_id: MediaFileId,
    position: Duration,
) -> Result<(), ScreenError> {
    // Another Screen can take the session just after this. The position is then saved all the same,
    // as if it had come a moment earlier
    if !context.screens.can_save_position(user_id, &ticket.screen) {
        return Err(ScreenError::PlayingElsewhere);
    }
    Ok(playback::record_position(context, user_id, media_file_id, position).await?)
}

/// Returns what the User's connected Screen plays, or None without one.
#[tracing::instrument(skip_all)]
pub async fn get_playback_session(
    context: &AppContext,
    user: &CurrentUser,
) -> anyhow::Result<Option<PlaybackSession>> {
    let Some((screen, shown)) = context.screens.active_screen(user.id) else {
        return Ok(None);
    };
    let playing = screen_playback::describe(&context.db, user.preferences.locale, shown).await?;
    Ok(playing.map(|playing| PlaybackSession { screen, playing }))
}
