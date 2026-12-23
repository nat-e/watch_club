//! Playback Sessions: playing a Media in one of the signed-in User's Players, saving how far they
//! are in it, and reading which Screen it plays on.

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
    db::Pool,
    domain::{
        accounts::{sessions::SessionToken, users::CurrentUser},
        contents::MediaId,
        library::media_files::MediaFileId,
        playback::{
            GetPlaybackError, Playback, PlaybackContent, PlaybackEpisode, PlaybackMedia,
            PlaybackPart,
        },
        playback_sessions::{self, PlaybackSession, RecordPositionError, ScreenId},
    },
    error::{self, ApiError, ErrorBody},
    routes::Json,
    utils::encryption::EncryptionKey,
};

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::new()
        .routes(routes!(get_playback_session, play))
        .routes(routes!(record_position))
}

/// Returns the signed-in User's Playback Session: the Screen that what they're watching plays on.
/// Null when they never played anything.
#[utoipa::path(
    get,
    path = "/me/playback-session",
    responses((status = OK, body = Option<PlaybackSession>)),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn get_playback_session(
    State(db): State<Pool>,
    current_user: CurrentUser,
) -> Result<Json<Option<PlaybackSession>>, ApiError> {
    let session = playback_sessions::get_playback_session(&db, current_user.id).await?;
    Ok(Json(session))
}

/// Plays the Media in this Player of the signed-in User, which becomes the Screen of their Playback
/// Session: their other Player stops. Returns what the Player plays: the Media Files that hold the
/// Media's Parts, in watching order, each with the URL its player streams it from, where the User
/// stopped, the TV Show Episodes it moves to, and its texts in the User's Locale.
///
/// Call it when the User plays something, never to load the same thing again, as it would take the
/// Playback Session back from the Screen they moved to.
#[utoipa::path(
    put,
    path = "/me/playback-session",
    request_body = PlayBody,
    responses(
        (status = OK, body = PlayedOnResponse),
        (status = NOT_FOUND, body = ErrorBody<PlayRequestError>, description = "The Media isn't in the Library, or no video holds it, as for a Book"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn play(
    State(context): State<AppContext>,
    session: CurrentSession,
    Json(body): Json<PlayBody>,
) -> Result<Json<PlayedOnResponse>, PlayRequestError> {
    let playback =
        playback_sessions::play(&context, &session.user, body.screen_id, body.media_id).await?;
    Ok(Json(PlayedOnResponse::Player {
        playback: playback_response(playback, &context.encryption_key, &session.token),
    }))
}

/// Saves how far the signed-in User is in the Media File this Player plays, which counts for each
/// Media it holds. From 90% of a Media, it's watched, and its position clears. Only the Screen of
/// their Playback Session saves it: a Player they left for another one can't.
#[utoipa::path(
    put,
    path = "/me/playback-session/position",
    request_body = RecordPositionBody,
    responses(
        (status = NO_CONTENT, description = "The position is saved"),
        (status = NOT_FOUND, body = ErrorBody<RecordPositionRequestError>, description = "There's no such video, or it holds no Media"),
        (status = CONFLICT, body = ErrorBody<RecordPositionRequestError>, description = "The User's Playback Session plays on another Screen"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn record_position(
    State(context): State<AppContext>,
    current_user: CurrentUser,
    Json(body): Json<RecordPositionBody>,
) -> Result<StatusCode, RecordPositionRequestError> {
    let position = Duration::try_from_secs_f64(body.position_seconds)
        .map_err(|_| RecordPositionRequestError::InvalidPosition)?;
    playback_sessions::record_position(
        &context,
        current_user.id,
        body.screen_id,
        body.media_file_id,
        position,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The Media to play, and the Player that asks.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = MediaToPlay)]
struct PlayBody {
    /// The Player's own ID, a UUID it makes up when it opens and keeps until it closes
    screen_id: ScreenId,
    media_id: MediaId,
}

/// How far the User is in a Media File, as the Player that plays it reports it.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = PlayerPosition)]
struct RecordPositionBody {
    /// The Player's own ID
    screen_id: ScreenId,
    media_file_id: MediaFileId,
    /// From the beginning of the Media File. Past its end, it counts as its end
    #[schema(minimum = 0)]
    position_seconds: f64,
}

/// The kind of Screen the Media plays on, with what that Screen needs to play it.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = PlayedOn)]
#[serde(tag = "screen", rename_all = "snake_case")]
enum PlayedOnResponse {
    /// The Player that asked
    Player { playback: PlaybackResponse },
}

/// What the Player plays for a Media, as the API sends it: each Media File comes with the URL its
/// player streams it from, and the TV Show Episodes it moves to.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = Playback)]
struct PlaybackResponse {
    content: PlaybackContent,
    media: PlaybackMedia,
    /// Each Part of the Media once, in watching order
    media_files: Vec<PlaybackMediaFileResponse>,
    /// Where the User stopped, or null to play it from the beginning of its first Media File
    #[schema(required = true)]
    start: Option<PlaybackStartResponse>,
    /// The TV Show Episode in the Library before it, which Previous goes to
    #[schema(required = true)]
    previous_episode: Option<PlaybackEpisode>,
    /// The next TV Show Episode, released or in the Library, that its Media Files don't hold, which
    /// Next and the end of its last Media File go to
    #[schema(required = true)]
    next_episode: Option<PlaybackEpisode>,
}

/// A Media File the Player plays, with where its player streams it from.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = PlaybackMediaFile)]
struct PlaybackMediaFileResponse {
    media_file_id: MediaFileId,
    /// Its master playlist, with a token that works while the User's session lasts
    stream_url: String,
    parts: Vec<PlaybackPart>,
}

/// Where the Player starts a Media that the User resumes.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = PlaybackStart)]
struct PlaybackStartResponse {
    /// One of the Playback's Media Files
    media_file_id: MediaFileId,
    /// How far into that Media File
    position_seconds: f64,
}

/// Returns what the Player plays, with a stream URL for each Media File: its master playlist, with
/// a stream token for the User's session.
fn playback_response(
    playback: Playback,
    encryption_key: &EncryptionKey,
    session: &SessionToken,
) -> PlaybackResponse {
    PlaybackResponse {
        content: playback.content,
        media: playback.media,
        media_files: playback
            .media_files
            .into_iter()
            .map(|media_file| {
                let token =
                    auth::mint_stream_token(encryption_key, session, media_file.media_file_id);
                PlaybackMediaFileResponse {
                    stream_url: format!(
                        "/api/media-files/{}/stream/main.m3u8?token={token}",
                        media_file.media_file_id,
                    ),
                    media_file_id: media_file.media_file_id,
                    parts: media_file.parts,
                }
            })
            .collect(),
        start: playback.start.map(|start| PlaybackStartResponse {
            media_file_id: start.media_file_id,
            position_seconds: start.position.as_secs_f64(),
        }),
        previous_episode: playback.previous_episode,
        next_episode: playback.next_episode,
    }
}

/// The failures of a request to play a Media.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum PlayRequestError {
    #[error("no such Media in the Library")]
    NotInLibrary,
    #[error(transparent)]
    #[serde(skip)]
    Internal(#[from] anyhow::Error),
}

impl From<GetPlaybackError> for PlayRequestError {
    fn from(error: GetPlaybackError) -> Self {
        match error {
            GetPlaybackError::NotInLibrary => Self::NotInLibrary,
            GetPlaybackError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for PlayRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NotInLibrary => StatusCode::NOT_FOUND,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}

/// The failures of a request to save a position.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum RecordPositionRequestError {
    #[error("no such video in the Library")]
    NotFound,
    #[error("the User's Playback Session plays on another Screen")]
    PlayingElsewhere,
    /// A negative position, or one no video reaches, which the API's 400 answers
    #[error("a position is a positive number of seconds")]
    #[serde(skip)]
    InvalidPosition,
    #[error(transparent)]
    #[serde(skip)]
    Internal(anyhow::Error),
}

impl From<RecordPositionError> for RecordPositionRequestError {
    fn from(error: RecordPositionError) -> Self {
        match error {
            RecordPositionError::NotFound => Self::NotFound,
            RecordPositionError::PlayingElsewhere => Self::PlayingElsewhere,
            RecordPositionError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for RecordPositionRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::PlayingElsewhere => StatusCode::CONFLICT,
            Self::InvalidPosition => {
                return ApiError::InvalidRequest(self.to_string()).into_response();
            }
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}
