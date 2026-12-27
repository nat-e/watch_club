//! What a Screen itself asks, whichever it is: a Player in a browser or on a phone, or a Chromecast. It
//! connects its WebSocket, moves to another Media File, and saves where it is.
//!
//! A Screen token signs each request, and nothing else does: the page that Google Cast opens on a TV is
//! on another origin, so these endpoints answer any. The cookie they'd ignore can't be used from there.
//!
//! The socket's messages are JSON objects, whose `kind` says what they are. The server sends
//! `ScreenMessage`, and the Screen `ScreenReport`.

use std::{pin::pin, time::Duration};

use axum::{
    extract::{
        State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::{
        Method, StatusCode,
        header::{AUTHORIZATION, CONTENT_TYPE},
    },
    response::{IntoResponse, Response},
    routing::any,
};
use futures_util::{Sink, SinkExt as _, Stream, StreamExt as _, stream};
use serde::{Deserialize, Serialize};
use tokio::time::{self, Instant, MissedTickBehavior};
use tower_http::cors::{Any, CorsLayer};
use tracing::Level;
use utoipa::{IntoParams, OpenApi, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    AppContext,
    auth::{self, ScreenRequest},
    domain::{
        accounts::preferences::Locale,
        contents::Image,
        library::media_files::MediaFileId,
        playback::{
            AudioTrackChoice, LastPlaying, Marker, MarkerKind, NeighboringFile, Playback,
            PlaybackContent, PlaybackMedia, PlaybackPart, PlayingTracks, QualityChoice, StartFrom,
            TrackChoice,
        },
        playback_sessions::{
            self, ScreenConnection, ScreenError, ScreenMessage, ScreenReport, ScreenTicket,
        },
    },
    error::{self, ApiError, ErrorBody},
    observability,
    routes::{Json, Query, answer_method_not_allowed, playback::stream_url},
    utils::{encryption::EncryptionKey, time::deserialize_seconds},
};

/// How often the server sends a ping, which the Screen answers
const PING_EVERY: Duration = Duration::from_secs(15);

/// How long the server hears nothing from a Screen before it counts as gone. Twice the time between
/// two pings, so one lost ping doesn't disconnect it
const SILENCE_TIMEOUT: Duration = Duration::from_secs(30);

/// How long a browser remembers that a page on another origin can send these requests, rather than ask
/// before each position
const CORS_MAX_AGE: Duration = Duration::from_hours(1);

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    // `Any` never lets a browser send its cookies. It also leaves `Authorization` out of the headers,
    // which a browser only sends when it's named
    let any_origin = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([Method::PUT])
        .allow_headers([AUTHORIZATION, CONTENT_TYPE])
        .max_age(CORS_MAX_AGE);
    // Not `routes!` for the socket, which only takes a GET: a WebSocket over HTTP/2 opens with a CONNECT
    let endpoints = OpenApiRouter::with_openapi(ScreenSocket::openapi())
        .route("/screen", any(connect_screen))
        .routes(routes!(open_media_file))
        .routes(routes!(record_position));
    // Before the layer, which then answers what a browser first asks with an OPTIONS rather than let it
    // be a method that the endpoints don't take
    answer_method_not_allowed(endpoints).layer(any_origin)
}

/// The socket's request, and its messages, whose types the apps get from the OpenAPI document.
#[derive(OpenApi)]
#[openapi(
    paths(connect_screen),
    components(schemas(ScreenMessage, ScreenReport))
)]
struct ScreenSocket;

/// The Screen that connects.
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct ScreenQuery {
    /// The Screen token: browsers can't send a header with a WebSocket
    token: String,
}

/// Opens the WebSocket of a Screen.
///
/// It opens even for one that another Screen took the session from, or whose device signed out, and says
/// `released`: a browser can't tell a refusal from a server that restarts, so the Screen would try again
/// forever.
#[utoipa::path(
    get,
    path = "/screen",
    params(ScreenQuery),
    responses(
        (status = SWITCHING_PROTOCOLS, description = "The WebSocket opens. The server sends `ScreenMessage`, and the Screen `ScreenReport`, as JSON"),
        (status = UNAUTHORIZED, description = "It isn't a Screen token"),
    ),
)]
async fn connect_screen(
    State(context): State<AppContext>,
    Query(query): Query<ScreenQuery>,
    upgrade: WebSocketUpgrade,
) -> Result<Response, StatusCode> {
    // Without a body, as nothing in a browser can read it
    let ticket = auth::read_screen_token(&context.encryption_key, &query.token)
        .ok_or(StatusCode::UNAUTHORIZED)?;
    Ok(upgrade.on_upgrade(async move |socket| {
        let connection = run_screen(context, ticket, socket);
        observability::with_error_scope(&[], "GET /api/screen", connection).await;
    }))
}

/// Runs the Screen's connection to its end. After a failure, the socket closes without a `released`, so
/// the Screen connects again.
async fn run_screen(context: AppContext, ticket: ScreenTicket, mut socket: WebSocket) {
    let result = match ScreenConnection::open(context, ticket).await {
        Ok(Some(screen)) => exchange_messages(screen, &mut socket).await,
        Ok(None) => {
            // Without it, the Screen asks again, and hears it then
            let _ = send(&mut socket, &ScreenMessage::Released).await;
            Ok(())
        }
        Err(error) => Err(error),
    };
    // Says goodbye, unless the Screen left first
    let _ = socket.close().await;

    if let Err(error) = result {
        tracing::event!(
            name: "playback_sessions.screen.connection_failed",
            Level::ERROR,
            exception.message = %format_args!("{error:#}"),
            "a Screen's connection failed",
        );
    }
}

/// Hands the Screen what the Remote asks, and follows its reports, until either side leaves, the Screen
/// falls silent, or it loses the User's Playback Session.
async fn exchange_messages(
    mut screen: ScreenConnection,
    socket: &mut WebSocket,
) -> anyhow::Result<()> {
    let (mut to_screen, from_screen) = socket.split();
    let mut reports = pin!(read_reports(from_screen));
    let mut pings = time::interval_at(Instant::now() + PING_EVERY, PING_EVERY);
    pings.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        let message = tokio::select! {
            report = reports.next() => {
                let Some(report) = report else {
                    return Ok(());
                };
                if screen.handle_report(report).await? {
                    continue;
                }
                ScreenMessage::Released
            }
            message = screen.next_message() => match message {
                Some(message) => message,
                None => return Ok(()),
            },
            _ = pings.tick() => ScreenMessage::Ping,
        };

        let is_last = message == ScreenMessage::Released;
        let has_left = send(&mut to_screen, &message).await.is_err();
        if is_last || has_left {
            return Ok(());
        }
    }
}

/// Returns the Screen's reports, until it leaves or falls silent. Any other frame counts as silence:
/// only a report checks that its device is still signed in.
fn read_reports<E>(
    frames: impl Stream<Item = Result<Message, E>> + Unpin,
) -> impl Stream<Item = ScreenReport> {
    stream::unfold(frames, async |mut frames| {
        // Around the whole wait: Tokio only checks the time of a new timeout once its frame isn't ready,
        // which a flood of frames could put off forever
        let report = time::timeout(SILENCE_TIMEOUT, next_report(&mut frames))
            .await
            .ok()??;
        Some((report, frames))
    })
}

/// Returns the next frame that is a report, or None once the Screen left.
async fn next_report<E>(
    frames: &mut (impl Stream<Item = Result<Message, E>> + Unpin),
) -> Option<ScreenReport> {
    while let Some(Ok(frame)) = frames.next().await {
        let Message::Text(text) = frame else {
            continue;
        };

        match serde_json::from_str(&text) {
            Ok(report) => return Some(report),
            Err(error) => tracing::event!(
                name: "playback_sessions.screen.report_unreadable",
                Level::WARN,
                exception.message = %error,
                "a Screen sent something other than a report",
            ),
        }
    }
    None
}

/// Sends the message to the Screen, unless it left.
async fn send(
    to_screen: &mut (impl Sink<Message, Error = axum::Error> + Unpin),
    message: &ScreenMessage,
) -> Result<(), axum::Error> {
    let json = serde_json::to_string(message).expect("a message is JSON");
    to_screen.send(Message::Text(json.into())).await
}

/// Moves the Screen to a Media File, as it does by itself: at the end of another one, or once a command
/// tells it to. The answer says where it starts, on which tracks, and the Media Files before and after it,
/// with its texts in the User's Locale.
#[utoipa::path(
    put,
    path = "/screen/media-file",
    request_body = OpenMediaFileBody,
    responses(
        (status = OK, body = PlaybackResponse),
        (status = NOT_FOUND, body = ErrorBody<ScreenRequestError>, description = "There's no such video, or it holds no Media"),
        (status = CONFLICT, body = ErrorBody<ScreenRequestError>, description = "Another Screen has the User's Playback Session, or the User stopped this one"),
    ),
    security(("screen_token" = [])),
)]
async fn open_media_file(
    State(context): State<AppContext>,
    request: ScreenRequest,
    Json(body): Json<OpenMediaFileBody>,
) -> Result<Json<PlaybackResponse>, ScreenRequestError> {
    let playback = playback_sessions::open_media_file(
        &context,
        &request.user,
        &request.ticket,
        body.media_file_id,
        body.start_from,
        body.last_playing,
    )
    .await?;
    Ok(Json(PlaybackResponse::new(
        playback,
        &context.encryption_key,
        &request.ticket,
    )))
}

/// Saves how far the User is in the Media File that the Screen plays, which counts for each Media it
/// holds. From 90% of a Media, or from its Credits, it's watched, and its position clears.
#[utoipa::path(
    put,
    path = "/screen/position",
    request_body = RecordPositionBody,
    responses(
        (status = NO_CONTENT, description = "The position is saved"),
        (status = NOT_FOUND, body = ErrorBody<ScreenRequestError>, description = "There's no such video, or it holds no Media"),
        (status = CONFLICT, body = ErrorBody<ScreenRequestError>, description = "Another Screen has the User's Playback Session"),
    ),
    security(("screen_token" = [])),
)]
async fn record_position(
    State(context): State<AppContext>,
    request: ScreenRequest,
    Json(body): Json<RecordPositionBody>,
) -> Result<StatusCode, ScreenRequestError> {
    playback_sessions::record_position(
        &context,
        request.user.id,
        &request.ticket,
        body.media_file_id,
        body.position,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The Media File that the Screen moves to.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = MediaFileToOpen)]
struct OpenMediaFileBody {
    media_file_id: MediaFileId,
    /// `beginning` when it follows another Media File
    start_from: StartFrom,
    /// What the Screen played before: of the same Content, it goes on in the same languages, and of the
    /// same Media File, with the same tracks. Else, or without it, it starts with the User's preferred
    /// tracks
    last_playing: Option<LastPlaying>,
}

/// How far the User is in a Media File, as the Screen that plays it says.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = ScreenPosition)]
struct RecordPositionBody {
    media_file_id: MediaFileId,
    /// From the beginning of the Media File. Past its end, it counts as its end
    #[serde(rename = "position_seconds", deserialize_with = "deserialize_seconds")]
    #[schema(value_type = f64, minimum = 0)]
    position: Duration,
}

/// What a Screen plays, as the API sends it: a Media File with the URL it streams it from, and the ones
/// it moves to.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = Playback)]
pub(super) struct PlaybackResponse {
    media_file_id: MediaFileId,
    /// Its master playlist, with a token that works while the User's session lasts. A Screen that
    /// can't be told to play one of several Qualities adds `quality`, the name of the one to list
    stream_url: String,
    content: PlaybackContent,
    /// The Media it holds, in watching order: two for a file of two Episodes
    media: Vec<PlaybackMedia>,
    /// The Parts to name in its title, in watching order: none when it holds the whole of its Media
    parts: Vec<PlaybackPart>,
    /// The picture of its first Media, else its Content's backdrop
    #[schema(required = true)]
    image: Option<Image>,
    /// Where it starts: 0 from the beginning, else where the User stopped in it, if they did
    start_seconds: f64,
    /// The parts of its video that WatchClub found, by start, then by end: at most one of each kind
    markers: Vec<MarkerResponse>,
    /// The Audio Tracks of its master playlist, with the same names, to tell the ID of the one playing
    audio_tracks: Vec<AudioTrackChoice>,
    /// The Text Track Choices of its master playlist, with the same names
    text_tracks: Vec<TrackChoice>,
    /// Those that it starts on, which are the defaults of its master playlist
    starting_tracks: PlayingTracks,
    /// Those that the Screen may play, the best first
    qualities: Vec<QualityChoice>,
    /// The one its texts are in
    locale: Locale,
    /// The one that Previous goes to
    #[schema(required = true)]
    previous: Option<NeighboringFile>,
    /// The one that Next and the end of the video go to
    #[schema(required = true)]
    next: Option<NeighboringFile>,
}

/// A part of a video that WatchClub found, such as its Intro.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = Marker)]
struct MarkerResponse {
    kind: MarkerKind,
    start_seconds: f64,
    /// The first second after it
    end_seconds: f64,
}

impl From<Marker> for MarkerResponse {
    fn from(marker: Marker) -> Self {
        Self {
            kind: marker.kind,
            start_seconds: marker.start.as_secs_f64(),
            end_seconds: marker.end.as_secs_f64(),
        }
    }
}

impl PlaybackResponse {
    pub(super) fn new(
        playback: Playback,
        encryption_key: &EncryptionKey,
        ticket: &ScreenTicket,
    ) -> Self {
        let Playback {
            playing,
            start,
            markers,
            audio_tracks,
            text_tracks,
            starting_tracks,
            qualities,
            locale,
            previous,
            next,
        } = playback;
        Self {
            media_file_id: playing.media_file_id,
            stream_url: stream_url(
                encryption_key,
                ticket.session_id,
                playing.media_file_id,
                starting_tracks,
                ticket.is_chromecast,
            ),
            content: playing.content,
            media: playing.media,
            parts: playing.parts,
            image: playing.image,
            start_seconds: start.as_secs_f64(),
            markers: markers.into_iter().map(MarkerResponse::from).collect(),
            audio_tracks,
            text_tracks,
            starting_tracks,
            qualities,
            locale,
            previous,
            next,
        }
    }
}

/// The failures of a request of a Screen.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
pub(super) enum ScreenRequestError {
    #[error("no such video in the Library")]
    NotFound,
    #[error("the User's Playback Session plays on another Screen")]
    PlayingElsewhere,
    #[error(transparent)]
    #[serde(skip)]
    Internal(anyhow::Error),
}

impl From<ScreenError> for ScreenRequestError {
    fn from(error: ScreenError) -> Self {
        match error {
            ScreenError::NotFound => Self::NotFound,
            ScreenError::PlayingElsewhere => Self::PlayingElsewhere,
            ScreenError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for ScreenRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::PlayingElsewhere => StatusCode::CONFLICT,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}

#[cfg(test)]
mod tests {
    use std::{convert::Infallible, pin::pin};

    use futures_util::future;

    use super::*;

    #[tokio::test(start_paused = true)]
    async fn counts_a_screen_silent_for_30_seconds_as_gone() {
        let started_at = Instant::now();
        // It answers a ping after 15 seconds, then nothing more, though its socket stays open
        let pong = stream::once(async {
            time::sleep(Duration::from_secs(15)).await;
            Ok::<_, Infallible>(Message::Text(r#"{"kind":"pong"}"#.into()))
        });
        let frames = Box::pin(pong.chain(stream::once(future::pending())));
        let mut reports = pin!(read_reports(frames));

        assert_eq!(reports.next().await, Some(ScreenReport::Pong));
        assert_eq!(reports.next().await, None);
        assert_eq!(started_at.elapsed(), Duration::from_secs(45));
    }

    #[tokio::test(start_paused = true)]
    async fn counts_a_screen_that_never_reports_as_gone() {
        let started_at = Instant::now();
        let frames = Box::pin(stream::unfold(0_u32, async |sent| {
            time::sleep(Duration::from_secs(10)).await;
            let frame = if sent % 2 == 0 {
                Message::Text("not a report".into())
            } else {
                Message::Ping("".into())
            };
            Some((Ok::<_, Infallible>(frame), sent + 1))
        }));
        let mut reports = pin!(read_reports(frames));

        assert_eq!(reports.next().await, None);
        assert_eq!(started_at.elapsed(), SILENCE_TIMEOUT);
    }
}
