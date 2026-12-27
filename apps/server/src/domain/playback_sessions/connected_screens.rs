//! The Screens connected to the server, in memory: a connection can't outlive the server, so a row
//! that named it would be wrong after a crash.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

use super::{ScreenId, casting::PlayerSnapshot, remote::RemoteCommand};
use crate::domain::accounts::users::UserId;

/// The TVs and the Players connected to the server. Part of `AppContext`, so that a request of the
/// Remote reaches the connection of its Screen: an Instance runs one server.
///
/// A User can have several for an instant, as one that lost their Playback Session leaves. Only the
/// one in the session's row counts.
#[derive(Clone, Debug, Default)]
pub struct ConnectedScreens {
    screens: Arc<Mutex<ScreensByKind>>,
}

/// TVs and Players are apart, so that a Player that connects with a TV's ID can't replace it. The
/// channels to them are unbounded, as they only hold what a User presses, for as long as their Screen
/// stays silent.
#[derive(Debug, Default)]
struct ScreensByKind {
    tvs: HashMap<ScreenKey, ConnectedTv>,
    players: HashMap<ScreenKey, ConnectedPlayer>,
}

/// With the User, as a Player makes up its own ID.
type ScreenKey = (UserId, ScreenId);

#[derive(Debug)]
struct ConnectedTv {
    connection_id: ConnectionId,
    signals: UnboundedSender<TvSignal>,
}

#[derive(Debug)]
struct ConnectedPlayer {
    connection_id: ConnectionId,
    signals: UnboundedSender<PlayerSignal>,
    /// None until it says what it shows
    last_report: Option<ReportedPlayer>,
}

/// Tells the connections of one Screen apart, as it can come back before its last one ends. A newer
/// connection has a greater one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ConnectionId(u64);

impl ConnectionId {
    /// Returns the ID of a connection that opens now.
    pub(super) fn next() -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        Self(NEXT_ID.fetch_add(1, Ordering::Relaxed))
    }
}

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
        let connection_id = ConnectionId::next();
        let tv = ConnectedTv {
            connection_id,
            signals,
        };
        self.lock().tvs.insert((user_id, screen_id), tv);
        (connection_id, heard_signals)
    }

    /// Adds the User's Player, as `connect_tv` does a TV. One that replaces its own older connection
    /// keeps the last report, so that the Remote doesn't lose it meanwhile. Returns None when a newer
    /// connection of it is already there.
    pub(super) fn connect_player(
        &self,
        user_id: UserId,
        screen_id: ScreenId,
        connection_id: ConnectionId,
    ) -> Option<UnboundedReceiver<PlayerSignal>> {
        let (signals, heard_signals) = mpsc::unbounded_channel();
        let key = (user_id, screen_id);

        let players = &mut self.lock().players;
        let has_newer = players
            .get(&key)
            .is_some_and(|player| player.connection_id > connection_id);
        if has_newer {
            return None;
        }

        let last_report = players.remove(&key).and_then(|player| player.last_report);
        let player = ConnectedPlayer {
            connection_id,
            signals,
            last_report,
        };
        players.insert(key, player);
        Some(heard_signals)
    }

    /// Removes the User's TV, unless a newer connection of it replaced this one. Returns whether it
    /// did.
    pub(super) fn disconnect_tv(
        &self,
        user_id: UserId,
        screen_id: ScreenId,
        connection_id: ConnectionId,
    ) -> bool {
        let tvs = &mut self.lock().tvs;
        let key = (user_id, screen_id);
        let is_current = tvs
            .get(&key)
            .is_some_and(|tv| tv.connection_id == connection_id);
        is_current && tvs.remove(&key).is_some()
    }

    /// Removes the User's Player, unless a newer connection of it replaced this one. Returns whether
    /// the Remote could show it until now, which it can't before the Player's first report.
    pub(super) fn disconnect_player(
        &self,
        user_id: UserId,
        screen_id: ScreenId,
        connection_id: ConnectionId,
    ) -> bool {
        let players = &mut self.lock().players;
        let key = (user_id, screen_id);
        let is_current = players
            .get(&key)
            .is_some_and(|player| player.connection_id == connection_id);
        is_current
            && players
                .remove(&key)
                .is_some_and(|player| player.last_report.is_some())
    }

    /// Returns whether the User's TV with this ID is connected.
    pub(super) fn is_tv_connected(&self, user_id: UserId, screen_id: ScreenId) -> bool {
        self.lock().tvs.contains_key(&(user_id, screen_id))
    }

    /// Returns what the User's Player with this ID last said it shows, or None when it isn't
    /// connected, or said nothing yet.
    pub(super) fn last_player_report(
        &self,
        user_id: UserId,
        screen_id: ScreenId,
    ) -> Option<ReportedPlayer> {
        self.lock()
            .players
            .get(&(user_id, screen_id))?
            .last_report
            .clone()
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
        if let Some(player) = self.lock().players.get_mut(&(user_id, screen_id))
            && player.connection_id == connection_id
        {
            player.last_report = Some(report);
        }
    }

    /// Has the User's connected Screens read their Playback Session again.
    pub(super) fn tell_of_change(&self, user_id: UserId) {
        let screens = self.lock();
        // One whose connection is ending has nothing more to hear
        for ((tv_user_id, _), tv) in &screens.tvs {
            if *tv_user_id == user_id {
                let _ = tv.signals.send(TvSignal::SessionChanged);
            }
        }
        for ((player_user_id, _), player) in &screens.players {
            if *player_user_id == user_id {
                let _ = player.signals.send(PlayerSignal::SessionChanged);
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
            .tvs
            .get(&(user_id, screen_id))
            .is_some_and(|tv| tv.signals.send(signal).is_ok())
    }

    /// Sends the command to the User's Player with this ID. Returns false when it isn't connected.
    pub(super) fn send_to_player(
        &self,
        user_id: UserId,
        screen_id: ScreenId,
        command: RemoteCommand,
    ) -> bool {
        self.lock()
            .players
            .get(&(user_id, screen_id))
            .is_some_and(|player| player.signals.send(PlayerSignal::Command(command)).is_ok())
    }

    /// Returns the Screens, also after a panic: nothing leaves them half-changed.
    fn lock(&self) -> MutexGuard<'_, ScreensByKind> {
        self.screens.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
