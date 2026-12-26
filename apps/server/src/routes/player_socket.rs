//! The socket of a Player in a browser: a WebSocket, as the server must know at once when its tab
//! closes, so that the Remote stops showing it.
//!
//! Its messages are JSON objects, whose `kind` says what they are. The server sends `PlayerMessage`,
//! and the Player `PlayerReport`.

use std::pin::pin;

use axum::{
    extract::{State, WebSocketUpgrade, ws::WebSocket},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::any,
};
use futures_util::{SinkExt as _, StreamExt as _};
use serde::{Deserialize, Serialize};
use tracing::Level;
use utoipa::{IntoParams, OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;

use crate::{
    AppContext,
    auth::CurrentSession,
    domain::playback_sessions::{
        PlayerConnection, PlayerReport, PlayerSignal, RemoteCommand, ScreenId,
    },
    error::{self, ErrorBody},
    observability,
    routes::{Query, screen_socket},
};

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    // Not `routes!`, which only takes a GET: a WebSocket over HTTP/2 opens with a CONNECT
    OpenApiRouter::with_openapi(PlayerSocket::openapi()).route("/player", any(connect_player))
}

/// The socket's request, and its messages, whose types the web app gets from the OpenAPI document.
#[derive(OpenApi)]
#[openapi(
    paths(connect_player),
    components(schemas(PlayerMessage, PlayerReport))
)]
struct PlayerSocket;

/// The Player that connects.
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct PlayerQuery {
    /// The Player's own ID
    screen_id: ScreenId,
}

/// Opens the WebSocket of a web Player of the signed-in User.
///
/// It opens even for one that isn't their Screen, and says `stop`: a browser can't tell a refusal from
/// a server that restarts, so the Player would try again forever.
#[utoipa::path(
    get,
    path = "/player",
    params(PlayerQuery),
    responses(
        (status = SWITCHING_PROTOCOLS, description = "The WebSocket opens. The server sends `PlayerMessage`, and the Player `PlayerReport`, as JSON"),
        (status = FORBIDDEN, body = ErrorBody<ConnectPlayerRequestError>, description = "A page of another origin asked"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn connect_player(
    State(context): State<AppContext>,
    session: CurrentSession,
    Query(query): Query<PlayerQuery>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Result<Response, ConnectPlayerRequestError> {
    if is_from_another_origin(&headers) {
        return Err(ConnectPlayerRequestError::AnotherOrigin);
    }

    Ok(upgrade.on_upgrade(async move |socket| {
        let connection = run_player(context, session, query.screen_id, socket);
        observability::with_error_scope(&[], "GET /api/player", connection).await;
    }))
}

/// Returns whether the browser says that a page of another origin sent the request, such as of a
/// sibling subdomain, whose requests carry the session cookie too.
///
/// Chrome doesn't send the header as it opens a WebSocket. What protects the socket there is the
/// `SameSite=Strict` cookie, which other sites' requests don't carry, and the Player's random
/// `screen_id`, without which the socket only gets a `stop`.
fn is_from_another_origin(headers: &HeaderMap) -> bool {
    headers
        .get("sec-fetch-site")
        .is_some_and(|site| site != "same-origin")
}

/// The failure of a request to connect a Player.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum ConnectPlayerRequestError {
    #[error("only WatchClub's own pages can connect a Player")]
    AnotherOrigin,
}

impl IntoResponse for ConnectPlayerRequestError {
    fn into_response(self) -> Response {
        error::response(StatusCode::FORBIDDEN, &self)
    }
}

/// Runs the Player's connection to its end. After a failure, the socket closes without a `stop`, so
/// the Player connects again.
async fn run_player(
    context: AppContext,
    session: CurrentSession,
    screen_id: ScreenId,
    mut socket: WebSocket,
) {
    let opened =
        PlayerConnection::open(context, session.token.id(), session.user.id, screen_id).await;
    let result = match opened {
        Ok(Some(player)) => exchange_messages(player, &mut socket).await,
        Ok(None) => {
            // Without it, the Player asks again, and hears it then
            let _ = screen_socket::send(&mut socket, &PlayerMessage::Stop).await;
            Ok(())
        }
        Err(error) => Err(error),
    };
    // Says goodbye, unless the Player left first
    let _ = socket.close().await;

    if let Err(error) = result {
        tracing::event!(
            name: "playback_sessions.player.connection_failed",
            Level::ERROR,
            exception.message = %format_args!("{error:#}"),
            "a Player's connection failed",
        );
    }
}

/// Hands the Player what the Remote asks, and follows its reports, until either side leaves, the
/// Player falls silent, or it's no longer the User's Screen.
async fn exchange_messages(
    mut player: PlayerConnection,
    socket: &mut WebSocket,
) -> anyhow::Result<()> {
    let (mut to_player, from_player) = socket.split();
    let mut reports = pin!(screen_socket::read_reports(from_player));
    let mut pings = screen_socket::ping_interval();

    loop {
        let message = tokio::select! {
            report = reports.next() => {
                let Some(report) = report else {
                    return Ok(());
                };
                if player.handle_report(report).await? {
                    continue;
                }
                PlayerMessage::Stop
            }
            signal = player.next_signal() => match signal {
                Some(PlayerSignal::SessionChanged) if player.holds_session().await? => continue,
                Some(PlayerSignal::SessionChanged) => PlayerMessage::Stop,
                Some(PlayerSignal::Command(command)) => PlayerMessage::Command { command },
                // A newer connection of the Player replaced this one
                None => return Ok(()),
            },
            _ = pings.tick() => PlayerMessage::Ping,
        };

        let is_last = matches!(message, PlayerMessage::Stop);
        let has_left = screen_socket::send(&mut to_player, &message).await.is_err();
        if is_last || has_left {
            return Ok(());
        }
    }
}

/// What the server tells a Player in a browser.
#[derive(Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum PlayerMessage {
    /// What the User did on the Remote, never `pick_quality` nor `stop_casting`
    Command { command: RemoteCommand },
    /// Another Screen has the User's Playback Session, or this browser signed out. The Player doesn't
    /// connect again
    Stop,
    /// Every 15 seconds, to answer with a `pong`. After 30 seconds without a message, the Player
    /// connects again
    Ping,
}
