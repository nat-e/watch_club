//! A TV's live connection: what the server tells it to play, and what it reports.

use std::time::Duration;

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::UnboundedReceiver;
use tracing::Level;
use utoipa::ToSchema;

use super::{
    ScreenId, announce_change,
    casting::TvTicket,
    connected_screens::{ConnectionId, TvSignal},
    observability::{self, CastStep},
    screen_playback::{self, ScreenPlayback, StartOutcome, read_connected_tv},
    store::{self, SavedSession},
};
use crate::{
    AppContext,
    changes::{Audience, Change},
    domain::{
        accounts::{
            preferences::Locale,
            sessions::{self, SessionId},
            users::{CurrentUser, UserId},
        },
        library::media_files::MediaFileId,
        playback,
    },
};

/// How long after a cast its TV can take over from the Player
const TIME_TO_TAKE_OVER: SignedDuration = SignedDuration::from_secs(30);

/// How long after its last report a TV that lost its connection can come back
const TIME_TO_COME_BACK: Duration = Duration::from_mins(2);

/// What a TV reports.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TvReport {
    /// Where it is in the Media File: every 10 seconds, paused or not, and when it plays, pauses or
    /// seeks. Only once the video plays, or is where the TV was told to start
    Position {
        media_file_id: MediaFileId,
        position_seconds: f64,
        is_paused: bool,
    },
    /// It played the Media File to its end
    Ended { media_file_id: MediaFileId },
    /// Google's player failed, as only the TV sees. Its URLs hold a token: they never go in it
    Error {
        /// Google's detailed error code
        #[schema(required = true)]
        code: Option<i64>,
        /// Google's reason for it, such as `LOAD_FAILED`
        #[schema(required = true)]
        reason: Option<String>,
        /// The code of Shaka Player, which Google's player uses
        #[schema(required = true)]
        shaka_code: Option<i64>,
        /// Whether it stopped the video, rather than recover
        is_fatal: bool,
    },
    /// It's still there: its answer to a ping
    Pong,
}

/// What a TV plays, and the language to tell it in.
#[derive(Clone, Debug, PartialEq)]
pub struct TvState {
    /// The Locale of the User who cast
    pub locale: Locale,
    pub playback: ScreenPlayback,
}

/// The reason a TV can't connect.
#[derive(Debug, thiserror::Error)]
pub enum OpenTvError {
    /// It came too late, another Screen has the User's Playback Session, or the device that cast
    /// signed out. It would get the same answer again
    #[error("the TV can't play the User's Playback Session")]
    Refused,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// A TV that plays a User's Playback Session, for as long as it stays connected. The User is on it
/// until this is dropped.
#[derive(Debug)]
pub struct TvConnection {
    context: AppContext,
    /// The sign-in of the device that cast, which the TV acts for
    session_id: SessionId,
    /// The User who cast
    user_id: UserId,
    screen_id: ScreenId,
    connection_id: ConnectionId,
    signals: UnboundedReceiver<TvSignal>,
}

impl TvConnection {
    /// Connects the TV: it takes the User's Playback Session over from the Player that cast to it,
    /// or comes back to it.
    #[tracing::instrument(skip_all)]
    pub async fn open(context: AppContext, ticket: TvTicket) -> Result<Self, OpenTvError> {
        let user = sessions::get_current_user_by_id(&context.db, &ticket.session_id)
            .await?
            .ok_or_else(refuse)?;
        let step = claim_session(&context, user.id, &ticket)
            .await?
            .ok_or_else(refuse)?;

        // Before the first read of the session, which `announce_change` causes: a Player that takes it
        // from now on tells this TV, and that read sees one that took it before
        let (connection_id, signals) = context
            .connected_screens
            .connect_tv(user.id, ticket.tv_screen_id);
        let connection = Self {
            context,
            session_id: ticket.session_id,
            user_id: user.id,
            screen_id: ticket.tv_screen_id,
            connection_id,
            signals,
        };
        observability::cast_stepped(step);
        announce_change(&connection.context, connection.user_id);
        Ok(connection)
    }

    /// Returns the sign-in the TV acts for, which its streams need a token of.
    pub const fn session_id(&self) -> SessionId {
        self.session_id
    }

    /// Waits for what the TV has to do: first `SessionChanged`, at once. Returns None once a newer
    /// connection of the TV replaced this one.
    ///
    /// Nothing is lost when its caller stops waiting, such as in a `select!`.
    pub async fn next_signal(&mut self) -> Option<TvSignal> {
        self.signals.recv().await
    }

    /// Returns what the TV plays now, or None when it has nothing more to play: the User's Playback
    /// Session ended, or plays on another Screen, or the device that cast signed out.
    pub async fn read_playback(&self) -> anyhow::Result<Option<TvState>> {
        let db = &self.context.db;
        // Their Locale and Prefer SDH may be what changed
        let Some(user) = sessions::get_current_user_by_id(db, &self.session_id).await? else {
            return Ok(None);
        };

        let playback = match store::read_session(db, user.id).await? {
            Some(SavedSession::Tv(tv)) if tv.screen_id == self.screen_id => {
                screen_playback::describe(db, &user, tv.tv_name, tv.playing).await?
            }
            _ => None,
        };
        Ok(playback.map(|playback| TvState {
            locale: user.preferences.locale,
            playback,
        }))
    }

    /// Follows what the TV reports. One about a Media File that no longer plays changes nothing.
    ///
    /// Once the device that cast signed out, any report ends the User's Playback Session.
    #[tracing::instrument(skip_all)]
    pub async fn handle_report(&self, report: TvReport) -> anyhow::Result<()> {
        let db = &self.context.db;
        let Some(user) = sessions::get_current_user_by_id(db, &self.session_id).await? else {
            store::end_session(db, self.user_id, self.screen_id, None).await?;
            // Also when the session was already gone, as with a deleted User: the TV hears nothing of
            // that by itself
            announce_change(&self.context, self.user_id);
            return Ok(());
        };

        match report {
            TvReport::Position {
                media_file_id,
                position_seconds,
                is_paused,
            } => {
                // Google's player can start a little before 0
                let position = Duration::try_from_secs_f64(position_seconds.max(0.0))?;
                self.save_position(media_file_id, position, is_paused).await
            }
            TvReport::Ended { media_file_id } => self.play_next(&user, media_file_id).await,
            TvReport::Error {
                code,
                reason,
                shaka_code,
                is_fatal,
            } => {
                log_error(code, reason.as_deref(), shaka_code, is_fatal);
                Ok(())
            }
            TvReport::Pong => Ok(()),
        }
    }

    /// Saves where the TV is, and the User's Watch Progress when it moved. They're then Watching Now,
    /// unless it's paused.
    async fn save_position(
        &self,
        media_file_id: MediaFileId,
        position: Duration,
        is_paused: bool,
    ) -> anyhow::Result<()> {
        let changes = store::save_report(
            &self.context.db,
            self.user_id,
            self.screen_id,
            media_file_id,
            position,
            is_paused,
        )
        .await?;
        let Some(changes) = changes else {
            return Ok(());
        };

        if changes.has_moved {
            let is_saved = self.save_progress(media_file_id, position).await?;
            // A TV that seeks while it's paused moves too
            if is_saved && !is_paused {
                self.context
                    .watching_now
                    .report(self.user_id, media_file_id);
            }
        }
        if changes.has_moved || changes.has_paused_or_resumed {
            self.context
                .changes
                .publish(Change::PlaybackSession, Audience::User(self.user_id));
        }
        Ok(())
    }

    /// Plays what follows the Media File that ended, or ends the User's Playback Session.
    async fn play_next(
        &self,
        user: &CurrentUser,
        ended_media_file_id: MediaFileId,
    ) -> anyhow::Result<()> {
        let db = &self.context.db;
        let tv = read_connected_tv(&self.context, user.id).await?;
        let Some(tv) = tv.filter(|tv| {
            tv.screen_id == self.screen_id && tv.playing.media_file_id == ended_media_file_id
        }) else {
            return Ok(());
        };

        // Its end, whatever the TV last reported: a short video may end before any report
        self.save_progress(ended_media_file_id, Duration::MAX)
            .await?;

        let outcome = match playback::get_next_media_file_id(db, ended_media_file_id).await? {
            Some(next_media_file_id) => {
                screen_playback::start_on_tv(
                    db,
                    user,
                    &tv,
                    Some(ended_media_file_id),
                    next_media_file_id,
                    Duration::ZERO,
                )
                .await?
            }
            None => StartOutcome::NotAvailable,
        };
        let has_changed = match outcome {
            StartOutcome::Started => true,
            StartOutcome::SessionLost => false,
            // Nothing follows it, or what does can't play
            StartOutcome::NotAvailable => {
                store::end_session(db, user.id, self.screen_id, Some(ended_media_file_id)).await?
            }
        };
        if has_changed {
            announce_change(&self.context, user.id);
        }
        Ok(())
    }

    /// Saves the User's Watch Progress, and returns whether it did: a Media File that no longer
    /// holds a Media has none.
    async fn save_progress(
        &self,
        media_file_id: MediaFileId,
        position: Duration,
    ) -> anyhow::Result<bool> {
        let saved =
            playback::record_position(&self.context, self.user_id, media_file_id, position).await;
        match saved {
            Ok(()) => Ok(true),
            Err(playback::RecordPositionError::NotFound) => Ok(false),
            Err(playback::RecordPositionError::Internal(error)) => Err(error),
        }
    }
}

impl Drop for TvConnection {
    /// Disconnects the TV, unless a newer connection of it replaced this one. It can come back:
    /// meanwhile, the User isn't on it.
    fn drop(&mut self) {
        let has_left = self.context.connected_screens.disconnect_tv(
            self.user_id,
            self.screen_id,
            self.connection_id,
        );
        if has_left {
            observability::cast_stepped(CastStep::Left);
            announce_change(&self.context, self.user_id);
        }
    }
}

/// Counts the cast as refused, and returns the error that says so.
fn refuse() -> OpenTvError {
    observability::cast_stepped(CastStep::Refused);
    OpenTvError::Refused
}

/// Has the TV hold the User's Playback Session, and returns whether it joined or came back. None
/// when it can't have it.
async fn claim_session(
    context: &AppContext,
    user_id: UserId,
    ticket: &TvTicket,
) -> anyhow::Result<Option<CastStep>> {
    let db = &context.db;

    let can_come_back =
        store::was_on_tv_within(db, user_id, ticket.tv_screen_id, TIME_TO_COME_BACK).await?;
    if can_come_back {
        return Ok(Some(CastStep::Rejoined));
    }

    let is_in_time = Timestamp::now().duration_since(ticket.issued_at) < TIME_TO_TAKE_OVER;
    let has_joined = is_in_time
        && store::move_to_tv(
            db,
            user_id,
            ticket.from_screen_id,
            ticket.tv_screen_id,
            &ticket.tv_name,
            &ticket.playing,
        )
        .await?;
    Ok(has_joined.then_some(CastStep::Joined))
}

/// Logs a failure of the TV's player: as an error when it stopped the video, which Sentry gets, else
/// as a warning.
fn log_error(code: Option<i64>, reason: Option<&str>, shaka_code: Option<i64>, is_fatal: bool) {
    if is_fatal {
        tracing::event!(
            name: "playback_sessions.tv.playback_failed",
            Level::ERROR,
            tv.error.code = code,
            tv.error.reason = reason,
            tv.error.shaka_code = shaka_code,
            "a TV failed to play a video",
        );
    } else {
        tracing::event!(
            name: "playback_sessions.tv.playback_recovered",
            Level::WARN,
            tv.error.code = code,
            tv.error.reason = reason,
            tv.error.shaka_code = shaka_code,
            "a TV had a playback error",
        );
    }
}
