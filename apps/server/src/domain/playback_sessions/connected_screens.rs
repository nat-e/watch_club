//! The Screens connected to the server, in memory: a connection can't outlive the server, so a row
//! that named it would be wrong after a crash.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use uuid::Uuid;

use super::{ScreenId, casting::PlayerSnapshot, remote::RemoteCommand};
use crate::domain::accounts::users::UserId;

/// The TVs and the Players connected to the server. Part of `AppContext`, so that a request of the
/// Remote reaches the connection of its Screen: an Instance runs one server.
///
/// A User can have several for an instant, as one that lost their Playback Session leaves. Only the
/// one in the session's row counts.
#[derive(Clone, Debug, Default)]
pub struct ConnectedScreens {
    screens: Arc<Mutex<ScreensByUser>>,
}

/// By User too, as a Player makes up its own ID.
type ScreensByUser = HashMap<(UserId, ScreenId), ConnectedScreen>;

/// The way to a Screen's connection.
#[derive(Debug)]
struct ConnectedScreen {
    connection_id: ConnectionId,
    link: ScreenLink,
}

/// What a connection hears depends on its Screen. The channels are unbounded, as they only hold what
/// a User presses, for as long as their Screen stays silent.
#[derive(Debug)]
enum ScreenLink {
    Tv(UnboundedSender<TvSignal>),
    Player {
        signals: UnboundedSender<PlayerSignal>,
        /// None until it says what it shows
        last_report: Option<ReportedPlayer>,
    },
}

/// Tells the connections of one Screen apart, as it can come back before its last one ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ConnectionId(Uuid);

/// What a TV's connection hears from the rest of the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TvSignal {
    /// The User's Playback Session changed: another Screen may have it, or the TV something else to
    /// play, as `TvConnection::read_playback` says
    SessionChanged,
    Play,
    Pause,
    Seek {
        position: Duration,
    },
}

/// What a Player's connection hears from the rest of the server.
#[derive(Clone, Debug, PartialEq)]
pub enum PlayerSignal {
    /// The User's Playback Session changed: another Screen may have it, as
    /// `PlayerConnection::holds_session` says
    SessionChanged,
    /// The User pressed something on the Remote
    Command(RemoteCommand),
}

/// What a Player last said it shows, and when.
#[derive(Clone, Debug)]
pub(super) struct ReportedPlayer {
    pub(super) screen_name: String,
    pub(super) shown: PlayerSnapshot,
    pub(super) reported_at: Instant,
}

impl ConnectedScreens {
    /// Adds the User's TV, and returns what its connection hears from then on. An older connection of
    /// the same TV hears nothing more.
    pub(super) fn connect_tv(
        &self,
        user_id: UserId,
        screen_id: ScreenId,
    ) -> (ConnectionId, UnboundedReceiver<TvSignal>) {
        let (signals, heard_signals) = mpsc::unbounded_channel();
        let connection_id = self.connect(user_id, screen_id, ScreenLink::Tv(signals));
        (connection_id, heard_signals)
    }

    /// Adds the User's Player, as `connect_tv` does a TV.
    pub(super) fn connect_player(
        &self,
        user_id: UserId,
        screen_id: ScreenId,
    ) -> (ConnectionId, UnboundedReceiver<PlayerSignal>) {
        let (signals, heard_signals) = mpsc::unbounded_channel();
        let link = ScreenLink::Player {
            signals,
            last_report: None,
        };
        (self.connect(user_id, screen_id, link), heard_signals)
    }

    fn connect(&self, user_id: UserId, screen_id: ScreenId, link: ScreenLink) -> ConnectionId {
        let connection_id = ConnectionId(Uuid::new_v4());
        let screen = ConnectedScreen {
            connection_id,
            link,
        };
        self.lock().insert((user_id, screen_id), screen);
        connection_id
    }

    /// Removes the User's Screen, unless a newer connection of it replaced this one. Returns whether
    /// the Remote could show it until now, which a Player's can't before its first report.
    pub(super) fn disconnect(
        &self,
        user_id: UserId,
        screen_id: ScreenId,
        connection_id: ConnectionId,
    ) -> bool {
        let mut screens = self.lock();
        let key = (user_id, screen_id);
        let is_current = screens
            .get(&key)
            .is_some_and(|screen| screen.connection_id == connection_id);
        if !is_current {
            return false;
        }

        screens
            .remove(&key)
            .is_some_and(|screen| match screen.link {
                ScreenLink::Tv(_) => true,
                ScreenLink::Player { last_report, .. } => last_report.is_some(),
            })
    }

    /// Returns whether the User's TV with this ID is connected.
    pub(super) fn is_tv_connected(&self, user_id: UserId, screen_id: ScreenId) -> bool {
        self.lock()
            .get(&(user_id, screen_id))
            .is_some_and(|screen| matches!(screen.link, ScreenLink::Tv(_)))
    }

    /// Returns what the User's Player with this ID last said it shows, or None when it isn't
    /// connected, or said nothing yet.
    pub(super) fn last_player_report(
        &self,
        user_id: UserId,
        screen_id: ScreenId,
    ) -> Option<ReportedPlayer> {
        match &self.lock().get(&(user_id, screen_id))?.link {
            ScreenLink::Player { last_report, .. } => last_report.clone(),
            ScreenLink::Tv(_) => None,
        }
    }

    /// Remembers what the User's Player says it shows, unless a newer connection of it replaced this
    /// one.
    pub(super) fn save_player_report(
        &self,
        user_id: UserId,
        screen_id: ScreenId,
        connection_id: ConnectionId,
        report: ReportedPlayer,
    ) {
        if let Some(screen) = self.lock().get_mut(&(user_id, screen_id))
            && screen.connection_id == connection_id
            && let ScreenLink::Player { last_report, .. } = &mut screen.link
        {
            *last_report = Some(report);
        }
    }

    /// Has the User's connected Screens read their Playback Session again.
    pub(super) fn tell_of_change(&self, user_id: UserId) {
        for ((screen_user_id, _), screen) in self.lock().iter() {
            if *screen_user_id != user_id {
                continue;
            }
            // One whose connection is ending has nothing more to hear
            match &screen.link {
                ScreenLink::Tv(signals) => {
                    let _ = signals.send(TvSignal::SessionChanged);
                }
                ScreenLink::Player { signals, .. } => {
                    let _ = signals.send(PlayerSignal::SessionChanged);
                }
            }
        }
    }

    /// Sends the signal to the User's TV with this ID. Returns false when it isn't connected.
    pub(super) fn send_to_tv(
        &self,
        user_id: UserId,
        screen_id: ScreenId,
        signal: TvSignal,
    ) -> bool {
        self.lock()
            .get(&(user_id, screen_id))
            .is_some_and(|screen| match &screen.link {
                ScreenLink::Tv(signals) => signals.send(signal).is_ok(),
                ScreenLink::Player { .. } => false,
            })
    }

    /// Sends the command to the User's Player with this ID. Returns false when it isn't connected.
    pub(super) fn send_to_player(
        &self,
        user_id: UserId,
        screen_id: ScreenId,
        command: RemoteCommand,
    ) -> bool {
        self.lock()
            .get(&(user_id, screen_id))
            .is_some_and(|screen| match &screen.link {
                ScreenLink::Player { signals, .. } => {
                    signals.send(PlayerSignal::Command(command)).is_ok()
                }
                ScreenLink::Tv(_) => false,
            })
    }

    /// Returns the Screens, also after a panic: nothing leaves them half-changed.
    fn lock(&self) -> MutexGuard<'_, ScreensByUser> {
        self.screens.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
