//! The socket of a TV: a WebSocket, as the server must know at once when a TV leaves, and the
//! browsers of TVs only open a few connections to a server, which the video needs.
//!
//! Its messages are JSON objects, whose `kind` says what they are. The server sends `TvMessage`, and
//! the TV `TvReport`.

use std::pin::pin;

use axum::{
    extract::{State, WebSocketUpgrade, ws::WebSocket},
    response::Response,
    routing::any,
};
use futures_util::{SinkExt as _, StreamExt as _};
use serde::{Deserialize, Serialize};
use tracing::Level;
use utoipa::{OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;

use crate::{
    AppContext, auth,
    domain::{
        accounts::{preferences::Locale, sessions::SessionId},
        playback::{MasterPlaylistOptions, PlayingTracks},
        playback_sessions::{
            OpenTvError, ScreenPlayback, TvConnection, TvReport, TvSignal, TvState, TvTicket,
        },
    },
    observability,
    routes::{Query, playback::stream_url, screen_socket},
    utils::encryption::EncryptionKey,
};

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    // The OpenAPI document can't describe a socket, only what goes through it
    OpenApiRouter::with_openapi(TvSchemas::openapi()).route("/tv", any(connect_tv))
}

/// The messages of the socket, whose types the TV's code gets from the OpenAPI document.
#[derive(OpenApi)]
#[openapi(components(schemas(TvMessage, TvReport)))]
struct TvSchemas;

/// The TV token, from the app that cast.
#[derive(Deserialize)]
struct TvTokenQuery {
    token: String,
}

/// Connects a TV with its token. The socket opens even for a TV that can't play, and says `stop`: a
/// browser can't tell a refusal from a server that restarts, so the TV would try again forever.
async fn connect_tv(
    State(context): State<AppContext>,
    Query(query): Query<TvTokenQuery>,
    upgrade: WebSocketUpgrade,
) -> Response {
    let ticket = auth::read_tv_token(&context.encryption_key, &query.token);
    upgrade.on_upgrade(async move |socket| {
        let connection = run_tv(context, ticket, socket);
        observability::with_error_scope(&[], "GET /api/tv", connection).await;
    })
}

/// Runs the TV's connection to its end. After a failure, the socket closes without a `stop`, so the
/// TV connects again.
async fn run_tv(context: AppContext, ticket: Option<TvTicket>, mut socket: WebSocket) {
    let encryption_key = context.encryption_key.clone();
    let opened = match ticket {
        Some(ticket) => TvConnection::open(context, ticket).await,
        None => Err(OpenTvError::Refused),
    };

    let result = match opened {
        Ok(tv) => exchange_messages(tv, &encryption_key, &mut socket).await,
        Err(OpenTvError::Refused) => {
            // Without it, the TV asks again, and hears it then
            let _ = screen_socket::send(&mut socket, &TvMessage::Stop).await;
            Ok(())
        }
        Err(OpenTvError::Internal(error)) => Err(error),
    };
    // Says goodbye, unless the TV left first
    let _ = socket.close().await;

    if let Err(error) = result {
        tracing::event!(
            name: "playback_sessions.tv.connection_failed",
            Level::ERROR,
            exception.message = %format_args!("{error:#}"),
            "a TV's connection failed",
        );
    }
}

/// Tells the TV what to play and what the Remote asks, and follows its reports, until either side
/// leaves, the TV falls silent, or it has nothing more to play.
async fn exchange_messages(
    mut tv: TvConnection,
    encryption_key: &EncryptionKey,
    socket: &mut WebSocket,
) -> anyhow::Result<()> {
    let (mut to_tv, from_tv) = socket.split();
    let mut reports = pin!(screen_socket::read_reports(from_tv));
    let mut pings = screen_socket::ping_interval();

    loop {
        let message = tokio::select! {
            report = reports.next() => {
                let Some(report) = report else {
                    return Ok(());
                };
                tv.handle_report(report).await?;
                continue;
            }
            signal = tv.next_signal() => match signal {
                Some(TvSignal::SessionChanged) => {
                    let state = tv.read_playback().await?;
                    state.map_or(TvMessage::Stop, |state| {
                        TvMessage::state(state, encryption_key, tv.session_id())
                    })
                }
                Some(TvSignal::Play) => TvMessage::Play,
                Some(TvSignal::Pause) => TvMessage::Pause,
                Some(TvSignal::Seek { position }) => TvMessage::Seek {
                    position_seconds: position.as_secs_f64(),
                },
                // A newer connection of the TV replaced this one
                None => return Ok(()),
            },
            _ = pings.tick() => TvMessage::Ping,
        };

        let is_last = matches!(message, TvMessage::Stop);
        let has_left = screen_socket::send(&mut to_tv, &message).await.is_err();
        if is_last || has_left {
            return Ok(());
        }
    }
}

/// What the server tells a TV.
#[derive(Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum TvMessage {
    /// What to play: first when the TV connects, then each time it changes. The TV loads it again
    /// for another `media_file_id`, or, from where it is, for another `quality` or when the IDs in
    /// `text_tracks` or their order change. Otherwise, it only switches to its tracks
    State {
        /// Its master playlist, with a token that changes in each message
        stream_url: String,
        /// The language its titles are in, which the TV names the Parts without a name in
        locale: Locale,
        playback: Box<ScreenPlayback>,
    },
    Play,
    Pause,
    Seek {
        /// In the Media File
        position_seconds: f64,
    },
    /// Nothing more to play. The TV closes, and doesn't connect again
    Stop,
    /// Every 15 seconds, to answer with a `pong`. After 30 seconds without a message, the TV
    /// connects again
    Ping,
}

impl TvMessage {
    /// Returns what the TV plays, with its URL, whose token is of the sign-in that cast, and with the
    /// User's Locale.
    fn state(state: TvState, encryption_key: &EncryptionKey, session_id: SessionId) -> Self {
        let TvState { locale, playback } = state;
        Self::State {
            stream_url: stream_url(
                encryption_key,
                session_id,
                playback.media_file_id,
                MasterPlaylistOptions {
                    starting_tracks: PlayingTracks {
                        audio_track_id: playback.audio_track_id,
                        text_track_id: playback.text_track_id,
                    },
                    is_for_chromecast: true,
                    quality_name: playback.quality.as_deref(),
                },
            ),
            locale,
            playback: Box::new(playback),
        }
    }
}
