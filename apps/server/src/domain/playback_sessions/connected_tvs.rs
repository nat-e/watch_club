//! The TVs connected to the server, in memory: a connection can't outlive the server, so a row that
//! named it would be wrong after a crash.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::ScreenId;
use crate::domain::accounts::users::UserId;

/// The TVs connected to the server, one per User at most. Part of `AppContext`, so that a request of
/// the Remote reaches the connection of its TV: an Instance runs one server.
#[derive(Clone, Debug)]
pub struct ConnectedTvs {
    tvs: Arc<Mutex<HashMap<UserId, ConnectedTv>>>,
    /// Ends the connections when the server stops
    shutdown: CancellationToken,
}

/// The way to a TV's connection.
#[derive(Debug)]
struct ConnectedTv {
    screen_id: ScreenId,
    connection_id: ConnectionId,
    /// Unbounded, as it only holds what a User presses, for as long as their TV stays silent
    signals: UnboundedSender<TvSignal>,
}

/// Tells the connections of one TV apart, as it can come back before its last one ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ConnectionId(Uuid);

/// What a TV's connection hears from the rest of the server.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum TvSignal {
    /// The User's Playback Session changed: another Screen may have it, or the TV something else to
    /// play
    SessionChanged,
    Play,
    Pause,
    Seek {
        position: Duration,
    },
}

impl ConnectedTvs {
    pub fn new(shutdown: CancellationToken) -> Self {
        Self {
            tvs: Arc::default(),
            shutdown,
        }
    }

    /// Adds the User's TV, and returns what its connection hears from then on. The connection it
    /// replaces, if any, hears nothing more.
    pub(super) fn connect(
        &self,
        user_id: UserId,
        screen_id: ScreenId,
    ) -> (ConnectionId, UnboundedReceiver<TvSignal>) {
        let connection_id = ConnectionId(Uuid::new_v4());
        let (signals, heard_signals) = mpsc::unbounded_channel();
        let connected_tv = ConnectedTv {
            screen_id,
            connection_id,
            signals,
        };
        self.lock().insert(user_id, connected_tv);
        (connection_id, heard_signals)
    }

    /// Removes the User's TV, unless a newer connection replaced this one. Returns whether it did.
    pub(super) fn disconnect(&self, user_id: UserId, connection_id: ConnectionId) -> bool {
        let mut tvs = self.lock();
        let is_current = tvs
            .get(&user_id)
            .is_some_and(|tv| tv.connection_id == connection_id);
        if is_current {
            tvs.remove(&user_id);
        }
        is_current
    }

    /// Returns whether the User's TV with this ID is connected.
    pub(super) fn is_connected(&self, user_id: UserId, screen_id: ScreenId) -> bool {
        self.lock()
            .get(&user_id)
            .is_some_and(|tv| tv.screen_id == screen_id)
    }

    /// Has the User's TV, if one is connected, read their Playback Session again.
    pub(super) fn tell_of_change(&self, user_id: UserId) {
        self.send(user_id, TvSignal::SessionChanged);
    }

    /// Sends the signal to the User's TV. Returns false when none is connected.
    pub(super) fn send(&self, user_id: UserId, signal: TvSignal) -> bool {
        self.lock()
            .get(&user_id)
            .is_some_and(|tv| tv.signals.send(signal).is_ok())
    }

    /// Waits until the server stops.
    pub(super) async fn server_stopped(&self) {
        self.shutdown.cancelled().await;
    }

    /// Returns the TVs, also after a panic: nothing leaves them half-changed.
    fn lock(&self) -> MutexGuard<'_, HashMap<UserId, ConnectedTv>> {
        self.tvs.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
