//! Playback Sessions: playing a Media File in one of the signed-in User's Players or on the TV they're
//! on, saving how far they are in it, casting it, controlling its Screen from the Remote, and listing
//! the other Users Watching Now.
//!
//! `tv` and `player_socket` have the other end: the sockets that a TV and a web Player connect to.

use std::time::Duration;

use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    AppContext,
    auth::{self, CurrentSession},
    domain::{
        accounts::{sessions::SessionId, users::CurrentUser},
        library::media_files::MediaFileId,
        playback::{
            LastPlaying, Marker, MarkerKind, MasterPlaylistOptions, NeighboringFile, Playback,
            PlaybackContent, PlaybackMedia, PlaybackPart, PlayingTracks, StartFrom, TrackChoice,
        },
        playback_sessions::{
            self, ControlScreenError, PlaybackSession, PlayerReportError, PlayerSnapshot,
            RemoteCommand, ScreenId, UpNextItem, UserWatchingNow,
        },
    },
    error::{self, ApiError, ErrorBody},
    routes::{
        Json,
        playback::{PlayRequestError, stream_url},
    },
    utils::{encryption::EncryptionKey, time::deserialize_seconds},
};

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::new()
        .routes(routes!(get_playback_session, play))
        .routes(routes!(record_position))
        .routes(routes!(cast))
        .routes(routes!(control_screen))
        .routes(routes!(list_up_next))
        .routes(routes!(list_watching_now))
}

/// Returns the signed-in User's Playback Session: the Screen that what they're watching plays on,
/// and what plays when the Remote controls it: a TV, or a Player in a browser. Null when they have
/// none.
#[utoipa::path(
    get,
    path = "/me/playback-session",
    responses((status = OK, body = Option<PlaybackSession>)),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn get_playback_session(
    State(context): State<AppContext>,
    current_user: CurrentUser,
) -> Result<Json<Option<PlaybackSession>>, ApiError> {
    let session = playback_sessions::get_playback_session(&context, &current_user).await?;
    Ok(Json(session))
}

/// Plays the Media File on the TV the signed-in User is on, else in this Player, which becomes the
/// Screen of their Playback Session: their other Player stops. The answer says which Screen plays it,
/// where it starts, and the Media Files before and after it, with its texts in the User's Locale.
///
/// Call it when the User plays something, never to load the same thing again, as it would take the
/// Playback Session back from the Screen they moved to.
#[utoipa::path(
    put,
    path = "/me/playback-session",
    request_body = PlayBody,
    responses(
        (status = OK, body = PlayedOnResponse),
        (status = NOT_FOUND, body = ErrorBody<PlayRequestError>, description = "There's no such video, such as once a better one replaced it, or it holds no Media"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn play(
    State(context): State<AppContext>,
    session: CurrentSession,
    Json(body): Json<PlayBody>,
) -> Result<Json<PlayedOnResponse>, PlayRequestError> {
    let played_on = playback_sessions::play(
        &context,
        &session.user,
        body.screen_id,
        body.media_file_id,
        body.start_from,
        body.last_playing,
    )
    .await?;
    Ok(Json(PlayedOnResponse {
        screen_id: played_on.screen_id,
        playback: PlaybackResponse::new(
            played_on.playback,
            &context.encryption_key,
            session.token.id(),
        ),
    }))
}

/// Saves how far the signed-in User is in the Media File this Player plays, which counts for each
/// Media it holds. From 90% of a Media, or from its Credits, it's watched, and its position clears.
/// Only the Screen of their Playback Session saves it: a Player they left for another one can't.
#[utoipa::path(
    put,
    path = "/me/playback-session/position",
    request_body = RecordPositionBody,
    responses(
        (status = NO_CONTENT, description = "The position is saved"),
        (status = NOT_FOUND, body = ErrorBody<PlayerReportRequestError>, description = "There's no such video, or it holds no Media"),
        (status = CONFLICT, body = ErrorBody<PlayerReportRequestError>, description = "The User's Playback Session plays on another Screen"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn record_position(
    State(context): State<AppContext>,
    current_user: CurrentUser,
    Json(body): Json<RecordPositionBody>,
) -> Result<StatusCode, PlayerReportRequestError> {
    playback_sessions::record_position(
        &context,
        current_user.id,
        body.screen_id,
        body.media_file_id,
        body.position,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Returns the token that lets a TV go on with what this Player of the signed-in User shows. The app
/// sends it to WatchClub's receiver page, on the TV, over Google Cast. The page connects to
/// `/api/tv` with it, within 30 seconds: the TV then becomes the Screen of the User's Playback
/// Session, and this Player stops. Until then, nothing changes.
#[utoipa::path(
    post,
    path = "/me/playback-session/cast",
    request_body = CastBody,
    responses(
        (status = OK, body = CastResponse),
        (status = NOT_FOUND, body = ErrorBody<PlayerReportRequestError>, description = "There's no such video, or it holds no Media"),
        (status = CONFLICT, body = ErrorBody<PlayerReportRequestError>, description = "The User's Playback Session plays on another Screen"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn cast(
    State(context): State<AppContext>,
    session: CurrentSession,
    Json(body): Json<CastBody>,
) -> Result<Json<CastResponse>, PlayerReportRequestError> {
    let ticket = playback_sessions::prepare_cast(
        &context,
        &session.user,
        session.token.id(),
        body.screen_id,
        body.tv_name,
        body.shown,
    )
    .await?;
    Ok(Json(CastResponse {
        token: auth::mint_tv_token(&context.encryption_key, &ticket),
    }))
}

/// Has the signed-in User's Screen follow a command of the Remote: the TV they're on, or their Player
/// in a browser. The Playback Session shows what it did once the Screen reports it.
#[utoipa::path(
    post,
    path = "/me/playback-session/commands",
    request_body = RemoteCommand,
    responses(
        (status = NO_CONTENT, description = "The Screen has the command"),
        (status = CONFLICT, body = ErrorBody<ControlScreenRequestError>, description = "The User's Playback Session doesn't play on a connected Screen"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody<ControlScreenRequestError>, description = "There's no such Media File, the one playing has no such track or Quality, or a Player can't do it: a Quality and the end of the cast are only for a TV"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn control_screen(
    State(context): State<AppContext>,
    current_user: CurrentUser,
    Json(command): Json<RemoteCommand>,
) -> Result<StatusCode, ControlScreenRequestError> {
    playback_sessions::control_screen(&context, &current_user, command).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Returns the next 10 Media Files that play on the Screen that the signed-in User's Remote controls,
/// up to the first TV Show Episode missing from the Library. Empty when it controls none.
#[utoipa::path(
    get,
    path = "/me/playback-session/up-next",
    responses((status = OK, body = Vec<UpNextItem>)),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn list_up_next(
    State(context): State<AppContext>,
    current_user: CurrentUser,
) -> Result<Json<Vec<UpNextItem>>, ApiError> {
    let items = playback_sessions::list_up_next(&context, &current_user).await?;
    Ok(Json(items))
}

/// Returns the other Users Watching Now, the last to start first, with what each plays, in the
/// signed-in User's Locale. A User is in it until a minute after the last position their Screen
/// saved.
#[utoipa::path(
    get,
    path = "/watching-now",
    responses((status = OK, body = Vec<UserWatchingNow>)),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn list_watching_now(
    State(context): State<AppContext>,
    current_user: CurrentUser,
) -> Result<Json<Vec<UserWatchingNow>>, ApiError> {
    let users = playback_sessions::list_watching_now(&context, &current_user).await?;
    Ok(Json(users))
}

/// The Media File to play, and the Player that asks.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = MediaFileToPlay)]
struct PlayBody {
    /// The Player's own ID, a UUID it makes up when it opens and keeps until it closes
    screen_id: ScreenId,
    media_file_id: MediaFileId,
    /// `beginning` when the Player moves to it from another Media File, else `last_position`
    start_from: StartFrom,
    /// What the Player played before, when it moves to this one: of the same Content, it goes on in
    /// the same languages. Else, or without it, it starts with the User's preferred tracks
    last_playing: Option<LastPlaying>,
}

/// How far the User is in a Media File, as the Player that plays it reports it.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = PlayerPosition)]
struct RecordPositionBody {
    /// The Player's own ID
    screen_id: ScreenId,
    media_file_id: MediaFileId,
    /// From the beginning of the Media File. Past its end, it counts as its end
    #[serde(rename = "position_seconds", deserialize_with = "deserialize_seconds")]
    #[schema(value_type = f64, minimum = 0)]
    position: Duration,
}

/// What the Player shows as its User casts, and the TV they picked.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = PlayerCast)]
struct CastBody {
    /// The Player's own ID
    screen_id: ScreenId,
    /// As Google Cast names it, such as Living Room
    tv_name: String,
    #[serde(flatten)]
    shown: PlayerSnapshot,
}

/// What the app sends to the TV.
#[derive(Serialize, ToSchema)]
#[schema(as = TvToken)]
struct CastResponse {
    token: String,
}

/// The Screen that a Media File plays on, with what plays.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = PlayedOn)]
struct PlayedOnResponse {
    /// The Player that asked, or the TV the User is on: the Player then plays nothing
    screen_id: ScreenId,
    playback: PlaybackResponse,
}

/// What a Player plays, as the API sends it: a Media File with the URL its player streams it from,
/// and the ones it moves to.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = Playback)]
struct PlaybackResponse {
    media_file_id: MediaFileId,
    /// Its master playlist, with a token that works while the User's session lasts
    stream_url: String,
    content: PlaybackContent,
    /// The Media it holds, in watching order: two for a file of two Episodes
    media: Vec<PlaybackMedia>,
    /// The Parts to name in its title, in watching order: none when it holds the whole of its Media
    parts: Vec<PlaybackPart>,
    /// Where it starts: 0 from the beginning, else where the User stopped in it, if they did
    start_seconds: f64,
    /// The parts of its video that WatchClub found, by start, then by end: at most one of each kind
    markers: Vec<MarkerResponse>,
    /// The Audio Tracks of its master playlist, with the same names, to tell the ID of the one playing
    audio_tracks: Vec<TrackChoice>,
    /// The Text Track Choices of its master playlist, with the same names
    text_tracks: Vec<TrackChoice>,
    /// Those that it starts on, which are the defaults of its master playlist
    starting_tracks: PlayingTracks,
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
    fn new(playback: Playback, encryption_key: &EncryptionKey, session_id: SessionId) -> Self {
        let Playback {
            playing,
            start,
            markers,
            audio_tracks,
            text_tracks,
            starting_tracks,
            previous,
            next,
            ..
        } = playback;
        Self {
            media_file_id: playing.media_file_id,
            stream_url: stream_url(
                encryption_key,
                session_id,
                playing.media_file_id,
                MasterPlaylistOptions {
                    starting_tracks,
                    is_for_chromecast: false,
                    quality_name: None,
                },
            ),
            content: playing.content,
            media: playing.media,
            parts: playing.parts,
            start_seconds: start.as_secs_f64(),
            markers: markers.into_iter().map(MarkerResponse::from).collect(),
            audio_tracks,
            text_tracks,
            starting_tracks,
            previous,
            next,
        }
    }
}

/// The failures of a request of a Player, to save its position or to cast.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum PlayerReportRequestError {
    #[error("no such video in the Library")]
    NotFound,
    #[error("the User's Playback Session plays on another Screen")]
    PlayingElsewhere,
    #[error(transparent)]
    #[serde(skip)]
    Internal(anyhow::Error),
}

impl From<PlayerReportError> for PlayerReportRequestError {
    fn from(error: PlayerReportError) -> Self {
        match error {
            PlayerReportError::NotFound => Self::NotFound,
            PlayerReportError::PlayingElsewhere => Self::PlayingElsewhere,
            PlayerReportError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for PlayerReportRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::PlayingElsewhere => StatusCode::CONFLICT,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}

/// The failures of a command of the Remote.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum ControlScreenRequestError {
    #[error("the User's Playback Session doesn't play on a connected Screen")]
    NoScreen,
    #[error("the Screen can't do this")]
    NotAvailable,
    #[error(transparent)]
    #[serde(skip)]
    Internal(anyhow::Error),
}

impl From<ControlScreenError> for ControlScreenRequestError {
    fn from(error: ControlScreenError) -> Self {
        match error {
            ControlScreenError::NoScreen => Self::NoScreen,
            ControlScreenError::NotAvailable => Self::NotAvailable,
            ControlScreenError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for ControlScreenRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NoScreen => StatusCode::CONFLICT,
            Self::NotAvailable => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}
