//! Playback Sessions, as the signed-in User's apps see them: playing a Media File, casting it to a TV,
//! controlling the Screen it plays on from the Remote, and listing the Users Watching Now.
//!
//! `screen` has the other end: what the Screen itself asks.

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
        accounts::users::CurrentUser,
        library::media_files::MediaFileId,
        playback_sessions::{
            self, NoScreen, PlayOutcome, PlaybackSession, PlayerSnapshot, Screen, ScreenCommand,
            ScreenId, UpNextItem, UserWatchingNow,
        },
    },
    error::{self, ApiError, ErrorBody},
    routes::{
        Json,
        playback::PlayRequestError,
        screen::{PlaybackResponse, ScreenRequestError},
    },
};

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::new()
        .routes(routes!(get_playback_session, play))
        .routes(routes!(cast))
        .routes(routes!(control_screen))
        .routes(routes!(list_up_next))
        .routes(routes!(list_watching_now))
}

/// Returns the signed-in User's Playback Session: their connected Screen, and what it plays. Null when
/// no Screen is connected.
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

/// Plays the Media File as the signed-in User presses Play on this Screen. When another Screen of theirs
/// is connected, it plays there instead, unless `take_over` moves it here.
///
/// Played here, it starts where they stopped in it, or where the other Screen is in it, with the same
/// tracks. The answer has a Screen token, which signs what the Screen itself then asks, under
/// `/api/screen`. Call it only when the User plays something, never to load the same thing again.
#[utoipa::path(
    put,
    path = "/me/playback-session",
    request_body = PlayBody,
    responses(
        (status = OK, body = PlayResponse),
        (status = NOT_FOUND, body = ErrorBody<PlayRequestError>, description = "There's no such video, such as once a better one replaced it, or it holds no Media"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn play(
    State(context): State<AppContext>,
    session: CurrentSession,
    Json(body): Json<PlayBody>,
) -> Result<Json<PlayResponse>, PlayRequestError> {
    let key = &context.encryption_key;
    let outcome = playback_sessions::play(
        &context,
        &session.user,
        session.token.id(),
        body.screen,
        body.media_file_id,
        body.take_over,
    )
    .await?;
    Ok(Json(match outcome {
        PlayOutcome::Here(playback, ticket) => PlayResponse::Here {
            playback: Box::new(PlaybackResponse::new(*playback, key, &ticket)),
            screen_token: auth::mint_screen_token(key, &ticket),
        },
        PlayOutcome::OnActiveScreen => PlayResponse::OnActiveScreen,
    }))
}

/// Returns the Screen token that lets a TV go on with what this Player of the signed-in User shows. The
/// app sends it to WatchClub's receiver page, on the TV, over Google Cast. The page connects to
/// `/api/screen` with it, within 30 seconds: the TV then gets the User's Playback Session, and this
/// Player stops. Until then, nothing changes.
#[utoipa::path(
    post,
    path = "/me/playback-session/cast",
    request_body = CastBody,
    responses(
        (status = OK, body = CastResponse),
        (status = NOT_FOUND, body = ErrorBody<ScreenRequestError>, description = "There's no such video, or it holds no Media"),
        (status = CONFLICT, body = ErrorBody<ScreenRequestError>, description = "The User's Playback Session plays on another Screen"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn cast(
    State(context): State<AppContext>,
    session: CurrentSession,
    Json(body): Json<CastBody>,
) -> Result<Json<CastResponse>, ScreenRequestError> {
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
        token: auth::mint_screen_token(&context.encryption_key, &ticket),
    }))
}

/// Has the signed-in User's connected Screen follow a command. The Playback Session shows what it did
/// once the Screen reports it.
#[utoipa::path(
    post,
    path = "/me/playback-session/commands",
    request_body = ScreenCommand,
    responses(
        (status = NO_CONTENT, description = "The Screen has the command"),
        (status = CONFLICT, body = ErrorBody<ControlScreenRequestError>, description = "The User has no connected Screen"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn control_screen(
    State(context): State<AppContext>,
    current_user: CurrentUser,
    Json(command): Json<ScreenCommand>,
) -> Result<StatusCode, ControlScreenRequestError> {
    playback_sessions::control_screen(&context, &current_user, command)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Returns the next 10 Media Files that play on the signed-in User's Screen, up to the first TV Show
/// Episode missing from the Library. Empty when no Screen is connected.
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

/// Returns the Users Watching Now, with what each plays, in the signed-in User's Locale: the signed-in
/// User first, then the others, the last to start first. A User is in it while their Screen is
/// connected and isn't paused.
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

/// The Media File to play, and the Screen that the User presses Play on.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = MediaFileToPlay)]
struct PlayBody {
    screen: Screen,
    media_file_id: MediaFileId,
    /// Whether to play here even when another Screen is connected, which then stops
    take_over: bool,
}

/// Where a Media File plays.
#[derive(Debug, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[schema(as = PlayOutcome)]
enum PlayResponse {
    /// On the Screen that asked
    Here {
        playback: Box<PlaybackResponse>,
        /// Signs what the Screen asks under `/api/screen`, while the User's session lasts
        screen_token: String,
    },
    /// On the other Screen that was already connected, which the Remote controls
    OnActiveScreen,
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
#[schema(as = ScreenToken)]
struct CastResponse {
    token: String,
}

/// The failure of a command of the Remote.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum ControlScreenRequestError {
    #[error("the User has no connected Screen")]
    NoScreen,
}

impl From<NoScreen> for ControlScreenRequestError {
    fn from(NoScreen: NoScreen) -> Self {
        Self::NoScreen
    }
}

impl IntoResponse for ControlScreenRequestError {
    fn into_response(self) -> Response {
        error::response(StatusCode::CONFLICT, &self)
    }
}
