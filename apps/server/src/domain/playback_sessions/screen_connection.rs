//! The live connection of a Screen: what it says it shows, and what it hears from the Remote. The
//! Screen drives itself: only the Remote, a cast and Watching Now need it.

use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::UnboundedReceiver;
use tracing::Level;
use utoipa::ToSchema;

use super::{
    ScreenTicket,
    casting::PlayerSnapshot,
    observability::{self, CastStep},
    remote::ScreenCommand,
    screens::{ConnectedAs, ConnectionId},
};
use crate::{
    AppContext,
    domain::{
        accounts::{sessions, users::UserId},
        playback::{AudioTrackChoice, QualityChoice, TrackChoice},
    },
};

/// What a Screen reports.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScreenReport {
    /// What it shows: once it's connected, then each time that changes, but as its position goes on
    Shown(ShownPlayback),
    /// Its video failed, for a Screen that can't report errors any other way, such as a Chromecast
    Failed {
        /// The player's codes for it. URLs hold a token: they never go in it
        error: String,
        /// Whether it stopped the video, rather than recover
        is_fatal: bool,
    },
    /// It's still there: its answer to a ping
    Pong,
}

/// What a Screen hears from the server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScreenMessage {
    /// What the User did on the Remote, or a Media File that they played on another Screen
    Command { command: ScreenCommand },
    /// Another Screen has the User's Playback Session, or this device signed out. The Screen stops, and
    /// doesn't connect again
    Released,
    /// Every 15 seconds, to answer with a `pong`. After 30 seconds without a message, the Screen
    /// connects again
    Ping,
}

/// What a Screen shows, and what the Remote offers for it: exactly what this Screen can do.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, ToSchema)]
pub struct ShownPlayback {
    pub snapshot: PlayerSnapshot,
    pub audio_tracks: Vec<AudioTrackChoice>,
    pub text_tracks: Vec<TrackChoice>,
    /// Empty when the User can't pick one, as on a phone
    pub qualities: Vec<QualityChoice>,
}

/// A connected Screen that has a User's Playback Session. Their apps show it from its first report
/// until this is dropped.
#[derive(Debug)]
pub struct ScreenConnection {
    context: AppContext,
    ticket: ScreenTicket,
    user_id: UserId,
    id: ConnectionId,
    messages: UnboundedReceiver<ScreenMessage>,
}

impl ScreenConnection {
    /// Connects the Screen: it comes back to the User's Playback Session, or takes it over from the
    /// Player that cast to it. Returns None when it can't have it, as once another Screen does, or when
    /// its device signed out.
    #[tracing::instrument(skip_all)]
    pub async fn open(context: AppContext, ticket: ScreenTicket) -> anyhow::Result<Option<Self>> {
        // Before the wait for the database, which can let a newer connection of the Screen pass
        let id = ConnectionId::next();
        let user = sessions::get_current_user_by_id(&context.db, &ticket.session_id).await?;
        let connected = user.and_then(|user| {
            let (connected_as, messages) = context.screens.connect(user.id, &ticket.screen, id)?;
            Some((user.id, connected_as, messages))
        });

        if ticket.is_chromecast {
            observability::cast_stepped(match &connected {
                Some((_, ConnectedAs::CastTarget, _)) => CastStep::Joined,
                Some((_, ConnectedAs::ActiveScreen, _)) => CastStep::Rejoined,
                None => CastStep::Refused,
            });
        }
        Ok(connected.map(|(user_id, _, messages)| Self {
            context,
            ticket,
            user_id,
            id,
            messages,
        }))
    }

    /// Waits for what the Screen has to hear. Returns None once it has nothing more to hear: the User
    /// stopped it, or it lost the session, which it first hears.
    ///
    /// Nothing is lost when its caller stops waiting, such as in a `select!`.
    pub async fn next_message(&mut self) -> Option<ScreenMessage> {
        self.messages.recv().await
    }

    /// Has the User's apps show what the Screen reports. One that lost the session changes nothing.
    /// Returns false once its device signed out: end the connection then.
    #[tracing::instrument(skip_all)]
    pub async fn handle_report(&self, report: ScreenReport) -> anyhow::Result<bool> {
        // Nothing tells this connection that its device signed out
        let user =
            sessions::get_current_user_by_id(&self.context.db, &self.ticket.session_id).await?;
        if user.is_none() {
            return Ok(false);
        }

        match report {
            ScreenReport::Shown(shown) => {
                self.context.screens.save_shown(
                    self.user_id,
                    self.ticket.screen.id,
                    self.id,
                    shown,
                );
            }
            ScreenReport::Failed { error, is_fatal } => log_failure(&error, is_fatal),
            ScreenReport::Pong => {}
        }
        Ok(true)
    }
}

impl Drop for ScreenConnection {
    fn drop(&mut self) {
        self.context
            .screens
            .disconnect(self.user_id, self.ticket.screen.id, self.id);
        if self.ticket.is_chromecast {
            observability::cast_stepped(CastStep::Left);
        }
    }
}

/// Logs a failure of the Screen's player: as an error when it stopped the video, which Sentry gets,
/// else as a warning.
fn log_failure(error: &str, is_fatal: bool) {
    if is_fatal {
        tracing::event!(
            name: "playback_sessions.screen.playback_failed",
            Level::ERROR,
            screen.error = error,
            "a Screen failed to play a video",
        );
    } else {
        tracing::event!(
            name: "playback_sessions.screen.playback_recovered",
            Level::WARN,
            screen.error = error,
            "a Screen had a playback error",
        );
    }
}
