//! Playback Sessions: what a User is watching now, on one Screen at a time: a Player or a TV.
//!
//! Every Player plays through `play`, which makes it the Screen, unless the User is on a TV: it then
//! plays there. A Player that is no longer the Screen hears of it over the changes stream and stops.
//! Until it does, `record_position` refuses what it reports, so that it can't move the User's Watch
//! Progress.
//!
//! Both play one Media File at a time. A Player moves to the next one by itself. For a TV, the server
//! does: `prepare_cast` gives the
//! ticket that a `TvConnection` opens with, and takes the session over. The connection then tells
//! the TV what to play, and follows what it reports.
//!
//! A Player in a browser can connect too, with a `PlayerConnection`: it still drives itself, but says
//! what it shows, and follows what the Remote asks. `control_screen` is the Remote's side, for both.
//!
//! The table says what plays on a TV, and `ConnectedScreens`, in memory, which Screens are there, with
//! what the Players show. A User is on a TV when one holds their session and is connected.
//!
//! `WatchingNow`, also in memory, says who is watching something, from the positions that the Screens
//! save.
//!
//! `playback` knows what a Media File holds, what follows it, and what a position in it means: this
//! domain only says which Screen plays it.

mod casting;
mod connected_screens;
mod observability;
mod player_connection;
mod remote;
mod screen_playback;
mod store;
mod tv_connection;
mod watching_now;

use std::time::Duration;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use self::screen_playback::{ControlledScreen, StartOutcome};
pub use self::{
    casting::{PlayerSnapshot, TvTicket, prepare_cast},
    connected_screens::{ConnectedScreens, PlayerSignal, TvSignal},
    player_connection::{PlayerConnection, PlayerReport},
    remote::{ControlScreenError, RemoteCommand, UpNextItem, control_screen, list_up_next},
    screen_playback::ScreenPlayback,
    tv_connection::{OpenTvError, TvConnection, TvReport, TvState},
    watching_now::{UserWatchingNow, WatchingNow, WatchingNowContent, list_watching_now},
};
use crate::{
    AppContext,
    changes::{Audience, Change},
    domain::{
        accounts::{
            preferences::UserPreferences,
            users::{CurrentUser, UserId},
        },
        library::media_files::MediaFileId,
        playback::{self, GetPlaybackError, LastPlaying, MediaFileToOpen, Playback, StartFrom},
    },
};

/// The unique ID of a Screen. A Player gives itself one when it opens and keeps it until it closes,
/// and a cast gives one to its TV.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(transparent)]
pub struct ScreenId(Uuid);

/// What a User is watching now, on one Screen.
#[derive(Clone, Debug, PartialEq, Serialize, ToSchema)]
pub struct PlaybackSession {
    /// The Screen it plays on. Any other Player of the User stops
    pub screen_id: ScreenId,
    /// What plays on the TV, or null while the User isn't on one: it plays in a Player, or the TV
    /// lost its connection
    #[schema(required = true)]
    pub tv: Option<ScreenPlayback>,
    /// What plays in a Player that the Remote controls, or null for a TV, or for a Player that isn't
    /// connected, such as the mobile app's
    #[schema(required = true)]
    pub player: Option<ScreenPlayback>,
}

/// What plays, and where: in the Player that asked, or on the TV the User is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayedOn {
    pub screen_id: ScreenId,
    pub playback: Playback,
}

/// The reason the server refuses what a Player says it plays, whether it saves its position or casts.
#[derive(Debug, thiserror::Error)]
pub enum PlayerReportError {
    /// There's no such video, or it holds no Media
    #[error("no such video in the Library")]
    NotFound,
    /// The User's Playback Session isn't on this Screen, such as once they played in another Player
    #[error("the User's Playback Session plays on another Screen")]
    PlayingElsewhere,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

impl From<playback::RecordPositionError> for PlayerReportError {
    fn from(error: playback::RecordPositionError) -> Self {
        match error {
            playback::RecordPositionError::NotFound => Self::NotFound,
            playback::RecordPositionError::Internal(error) => Self::Internal(error),
        }
    }
}

/// Plays the Media File on the TV the User is on, else in their Player with this ID, and returns
/// which.
///
/// That Player becomes the Screen of their Playback Session, so the one that was stops. Playing
/// again on the same Screen takes nothing from anyone, and playing what the TV already plays changes
/// nothing, wherever it's asked to start.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn play(
    context: &AppContext,
    user: &CurrentUser,
    screen_id: ScreenId,
    media_file_id: MediaFileId,
    start_from: StartFrom,
    last_playing: Option<LastPlaying>,
) -> Result<PlayedOn, GetPlaybackError> {
    // First, so that a Media File that can't play stops nothing
    let playback = playback::get_playback(
        &context.db,
        user,
        MediaFileToOpen {
            media_file_id,
            start_from,
            last_playing,
            is_for_chromecast: false,
        },
    )
    .await?;

    if let Some(tv) = screen_playback::read_connected_tv(context, user.id).await? {
        let on_tv = PlayedOn {
            screen_id: tv.screen_id,
            playback: playback.clone(),
        };
        if tv.playing.media_file_id == media_file_id {
            return Ok(on_tv);
        }
        let start = playback.start;
        match screen_playback::start_on_tv(&context.db, user, &tv, None, media_file_id, start)
            .await?
        {
            StartOutcome::Started => {
                announce_change(context, user.id);
                return Ok(on_tv);
            }
            StartOutcome::NotAvailable => return Err(GetPlaybackError::NotInLibrary),
            // This Player takes the session
            StartOutcome::SessionLost => {}
        }
    }

    // A TV that connects meanwhile finds that it lost the session: see `TvConnection::open`
    if store::move_to_player(&context.db, user.id, screen_id).await? {
        announce_change(context, user.id);
    }
    Ok(PlayedOn {
        screen_id,
        playback,
    })
}

/// Saves where the User is in the Media File that this Player plays, in their Watch Progress, as
/// long as their Playback Session is on this Screen. They're then Watching Now.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn record_position(
    context: &AppContext,
    user_id: UserId,
    screen_id: ScreenId,
    media_file_id: MediaFileId,
    position: Duration,
) -> Result<(), PlayerReportError> {
    // Another Screen can take the session just after this. The position is then saved all the same,
    // as if it had come a moment earlier
    if !store::is_on_player(&context.db, user_id, screen_id).await? {
        return Err(PlayerReportError::PlayingElsewhere);
    }

    playback::record_position(context, user_id, media_file_id, position).await?;
    context.watching_now.report(user_id, media_file_id);
    Ok(())
}

/// Returns the User's Playback Session, or None when they have none.
#[tracing::instrument(skip_all)]
pub async fn get_playback_session(
    context: &AppContext,
    user: &CurrentUser,
) -> anyhow::Result<Option<PlaybackSession>> {
    let Some(session) = store::read_session(&context.db, user.id).await? else {
        return Ok(None);
    };

    let db = &context.db;
    let screen_id = session.screen_id();
    let (tv, player) = match screen_playback::controlled_screen(context, user.id, session) {
        None => (None, None),
        Some(ControlledScreen::Tv(tv)) => (
            screen_playback::describe(db, user, tv.tv_name, tv.playing).await?,
            None,
        ),
        Some(ControlledScreen::Player(player)) => (
            None,
            screen_playback::describe(db, user, player.screen_name, player.playing).await?,
        ),
    };
    Ok(Some(PlaybackSession {
        screen_id,
        tv,
        player,
    }))
}

/// Has the User's TV and Remote, if any, follow their new preferences. Call it once the change is
/// committed.
pub fn announce_preferences_changed(
    context: &AppContext,
    user_id: UserId,
    previous: &UserPreferences,
    current: &UserPreferences,
) {
    // They change the names and the Text Track Choices of what plays. The other preferences only
    // matter when a Media File starts
    if previous.locale != current.locale || previous.prefers_sdh != current.prefers_sdh {
        announce_change(context, user_id);
    }
}

/// Tells the User's apps, and their connected Screens, if any, that their Playback Session changed.
/// Each reads it again. Call it once the change is committed.
fn announce_change(context: &AppContext, user_id: UserId) {
    context
        .changes
        .publish(Change::PlaybackSession, Audience::User(user_id));
    context.connected_screens.tell_of_change(user_id);
}
