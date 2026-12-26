//! The live connection of a Player in a browser: what it says it shows, and what the Remote asks of
//! it. The Player still drives itself, and plays without it: only the Remote needs it.

use std::time::Instant;

use serde::Deserialize;
use tokio::sync::mpsc::UnboundedReceiver;
use utoipa::ToSchema;

use super::{
    ScreenId,
    casting::PlayerSnapshot,
    connected_screens::{ConnectionId, PlayerSignal, ReportedPlayer},
    store,
};
use crate::{
    AppContext,
    changes::{Audience, Change},
    domain::accounts::{
        sessions::{self, SessionId},
        users::UserId,
    },
};

/// What a Player in a browser reports.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlayerReport {
    /// What it shows: once it's connected, then each time that changes, but as its position goes on
    Shown {
        /// The browser and its system, such as Chrome on Mac, in the User's Locale
        screen_name: String,
        shown: PlayerSnapshot,
    },
    /// It's still there: its answer to a ping
    Pong,
}

/// A Player in a browser that plays a User's Playback Session, for as long as it stays connected.
/// Their Remote controls it from its first report until this is dropped.
#[derive(Debug)]
pub struct PlayerConnection {
    context: AppContext,
    /// The sign-in of the Player's browser
    session_id: SessionId,
    user_id: UserId,
    screen_id: ScreenId,
    connection_id: ConnectionId,
    signals: UnboundedReceiver<PlayerSignal>,
}

impl PlayerConnection {
    /// Connects the Player, or returns None when it isn't the User's Screen, or when it already
    /// connected again meanwhile.
    #[tracing::instrument(skip_all)]
    pub async fn open(
        context: AppContext,
        session_id: SessionId,
        user_id: UserId,
        screen_id: ScreenId,
    ) -> anyhow::Result<Option<Self>> {
        // Before the wait for the database, which can let a newer connection of the Player pass
        let connection_id = ConnectionId::next();

        // A Player that can't connect never takes the place of another connection
        if !holds_session(&context, session_id, user_id, screen_id).await? {
            return Ok(None);
        }

        let signals = context
            .connected_screens
            .connect_player(user_id, screen_id, connection_id);
        let Some(signals) = signals else {
            return Ok(None);
        };
        let connection = Self {
            context,
            session_id,
            user_id,
            screen_id,
            connection_id,
            signals,
        };
        // Another Screen may have taken the session just before. One that takes it from now on tells this
        // Player
        let holds_session = connection.holds_session().await?;
        Ok(holds_session.then_some(connection))
    }

    /// Waits for what the Player has to hear. Returns None once a newer connection of the Player
    /// replaced this one.
    ///
    /// Nothing is lost when its caller stops waiting, such as in a `select!`.
    pub async fn next_signal(&mut self) -> Option<PlayerSignal> {
        self.signals.recv().await
    }

    /// Returns whether the Player is still the User's Screen, and its browser still signed in.
    pub async fn holds_session(&self) -> anyhow::Result<bool> {
        holds_session(&self.context, self.session_id, self.user_id, self.screen_id).await
    }

    /// Has the User's Remote show what the Player reports. Returns false, and changes nothing, once
    /// another Screen has the session or the browser signed out: end the connection then.
    #[tracing::instrument(skip_all)]
    pub async fn handle_report(&self, report: PlayerReport) -> anyhow::Result<bool> {
        // Nothing tells this connection that its browser signed out
        if !self.holds_session().await? {
            return Ok(false);
        }

        match report {
            PlayerReport::Shown { screen_name, shown } => {
                self.context.connected_screens.save_player_report(
                    self.user_id,
                    self.screen_id,
                    self.connection_id,
                    ReportedPlayer {
                        screen_name,
                        shown,
                        reported_at: Instant::now(),
                    },
                );
                self.announce_to_apps();
            }
            PlayerReport::Pong => {}
        }
        Ok(true)
    }

    /// Tells the User's apps that what the Remote shows changed. The Screen of their Playback Session
    /// didn't, so this Player has nothing to read again.
    fn announce_to_apps(&self) {
        self.context
            .changes
            .publish(Change::PlaybackSession, Audience::User(self.user_id));
    }
}

impl Drop for PlayerConnection {
    /// Disconnects the Player, unless a newer connection of it replaced this one. It can come back:
    /// meanwhile, the Remote doesn't show it.
    fn drop(&mut self) {
        let was_on_remote = self.context.connected_screens.disconnect_player(
            self.user_id,
            self.screen_id,
            self.connection_id,
        );
        if was_on_remote {
            self.announce_to_apps();
        }
    }
}

/// Returns whether the User's Playback Session is in this Player, and its browser signed in.
async fn holds_session(
    context: &AppContext,
    session_id: SessionId,
    user_id: UserId,
    screen_id: ScreenId,
) -> anyhow::Result<bool> {
    let user = sessions::get_current_user_by_id(&context.db, &session_id).await?;
    Ok(user.is_some() && store::is_on_player(&context.db, user_id, screen_id).await?)
}
