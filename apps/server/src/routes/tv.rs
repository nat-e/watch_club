//! The socket of a TV: a WebSocket, as the server must know at once when a TV leaves, and the
//! browsers of TVs only open a few connections to a server, which the video needs.
//!
//! Its messages are JSON objects, whose `kind` says what they are. The server sends `TvMessage`, and
//! the TV `TvReport`.

use std::{pin::pin, time::Duration};

use axum::{
    extract::{
        State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    response::Response,
    routing::any,
};
use futures_util::{Sink, SinkExt as _, Stream, StreamExt as _, stream};
use serde::{Deserialize, Serialize};
use tokio::time::{self, Instant};
use tracing::Level;
use utoipa::{OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;

use crate::{
    AppContext, auth,
    domain::{
        accounts::{preferences::Locale, sessions::SessionId},
        playback_sessions::{OpenTvError, TvConnection, TvMessage, TvPlayback, TvReport, TvTicket},
    },
    observability,
    routes::{Query, playback::stream_url},
    utils::encryption::EncryptionKey,
};

/// The path of the socket, which names its errors
const TV_PATH: &str = "/tv";

/// How often the server sends a ping, which the TV answers
const PING_EVERY: Duration = Duration::from_secs(15);

/// How long the server hears nothing from a TV before it counts as gone. Twice the time between two
/// pings, so one lost ping doesn't disconnect it
const SILENCE_TIMEOUT: Duration = Duration::from_secs(30);

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    // The OpenAPI document can't describe a socket, only what goes through it
    OpenApiRouter::with_openapi(TvSchemas::openapi()).route(TV_PATH, any(connect_tv))
}

/// The messages of the socket, whose types the TV's code gets from the OpenAPI document.
#[derive(OpenApi)]
#[openapi(components(schemas(TvMessageBody, TvReport)))]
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
            let _ = send(&mut socket, &TvMessageBody::Stop).await;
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
    let mut reports = pin!(read_reports(from_tv));
    let mut pings = time::interval_at(Instant::now() + PING_EVERY, PING_EVERY);

    loop {
        let message = tokio::select! {
            report = reports.next() => {
                let Some(report) = report else {
                    return Ok(());
                };
                tv.handle_report(report).await?;
                continue;
            }
            message = tv.next_message() => {
                let Some(message) = message? else {
                    return Ok(());
                };
                TvMessageBody::new(message, encryption_key, &tv)
            }
            _ = pings.tick() => TvMessageBody::Ping,
        };

        let is_last = matches!(message, TvMessageBody::Stop);
        let has_left = send(&mut to_tv, &message).await.is_err();
        if is_last || has_left {
            return Ok(());
        }
    }
}

/// Returns the TV's reports, until it leaves or falls silent.
fn read_reports<E>(
    frames: impl Stream<Item = Result<Message, E>> + Unpin,
) -> impl Stream<Item = TvReport> {
    stream::unfold(frames, async |mut frames| {
        loop {
            let frame = time::timeout(SILENCE_TIMEOUT, frames.next())
                .await
                .ok()??
                .ok()?;
            let Message::Text(text) = frame else {
                continue;
            };

            match serde_json::from_str(&text) {
                Ok(report) => return Some((report, frames)),
                Err(error) => tracing::event!(
                    name: "playback_sessions.tv.report_unreadable",
                    Level::WARN,
                    exception.message = %error,
                    "a TV sent something other than a report",
                ),
            }
        }
    })
}

/// Sends the message to the TV, unless it left.
async fn send(
    to_tv: &mut (impl Sink<Message, Error = axum::Error> + Unpin),
    message: &TvMessageBody,
) -> Result<(), axum::Error> {
    let json = serde_json::to_string(message).expect("a message is JSON");
    to_tv.send(Message::Text(json.into())).await
}

/// What the server tells a TV.
#[derive(Serialize, ToSchema)]
#[schema(as = TvMessage)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum TvMessageBody {
    /// What to play: first when the TV connects, then each time it changes. The TV loads it again
    /// for another `media_file_id`, or another `quality`, then from where it is. Otherwise, it only
    /// switches to its tracks
    State {
        /// Its master playlist, with a token that changes in each message
        stream_url: String,
        /// The language its titles are in, which the TV names the Parts without a name in
        locale: Locale,
        playback: Box<TvPlayback>,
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

impl TvMessageBody {
    /// Returns the message as the TV gets it: what it plays comes with its URL, whose token is of
    /// the sign-in that cast, and with the User's Locale.
    fn new(message: TvMessage, encryption_key: &EncryptionKey, tv: &TvConnection) -> Self {
        match message {
            TvMessage::State(playback) => Self::State {
                stream_url: tv_stream_url(&playback, encryption_key, tv.session_id()),
                locale: tv.locale(),
                playback,
            },
            TvMessage::Play => Self::Play,
            TvMessage::Pause => Self::Pause,
            TvMessage::Seek { position_seconds } => Self::Seek { position_seconds },
            TvMessage::Stop => Self::Stop,
        }
    }
}

/// Returns the URL the TV streams the Media File from, in the Quality picked.
fn tv_stream_url(
    playback: &TvPlayback,
    encryption_key: &EncryptionKey,
    session_id: SessionId,
) -> String {
    let mut url = stream_url(encryption_key, session_id, playback.media_file_id);
    url.push_str("&for_tv=true");
    if let Some(quality) = &playback.quality {
        url.push_str("&quality=");
        url.push_str(quality);
    }
    url
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use futures_util::future;

    use super::*;

    #[tokio::test(start_paused = true)]
    async fn counts_a_tv_silent_for_30_seconds_as_gone() {
        let started_at = Instant::now();
        // It answers a ping after 15 seconds, then nothing more, though its socket stays open
        let pong = stream::once(async {
            time::sleep(Duration::from_secs(15)).await;
            Ok::<_, Infallible>(Message::Text(r#"{"kind":"pong"}"#.into()))
        });
        let frames = Box::pin(pong.chain(stream::once(future::pending())));
        let mut reports = pin!(read_reports(frames));

        assert_eq!(reports.next().await, Some(TvReport::Pong));
        assert_eq!(reports.next().await, None);
        assert_eq!(started_at.elapsed(), Duration::from_secs(45));
    }
}
