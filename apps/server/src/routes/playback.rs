//! Playback: what the Player plays for a Media, and the HLS files its player streams.

use axum::{
    body::Body,
    extract::State,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    ApiContext,
    auth::{self, CurrentSession, StreamUser},
    db::Pool,
    domain::{
        accounts::sessions::SessionToken,
        contents::MediaId,
        library::media_files::MediaFileId,
        playback::{
            self, GetPlaybackError, Playback, PlaybackContent, PlaybackMedia, PlaybackPart,
            StreamError, StreamFile, Streams,
        },
    },
    error::{self, ApiError, ErrorBody},
    routes::{Json, Path},
    utils::encryption::EncryptionKey,
};

pub(super) fn routes() -> OpenApiRouter<ApiContext> {
    OpenApiRouter::new()
        .routes(routes!(get_playback))
        .routes(routes!(get_master_playlist))
        // The files under a stream, whose paths hold slashes, which the OpenAPI document can't
        // describe: only players fetch them, by following the playlists
        .route(
            "/media-files/{media_file_id}/stream/{*file}",
            get(get_stream_file),
        )
}

/// What the Player plays for a Media, as the API sends it: each Media File comes with the URL its
/// player streams it from.
#[derive(Debug, Serialize, ToSchema)]
struct PlaybackResponse {
    content: PlaybackContent,
    media: PlaybackMedia,
    /// Each Part of the Media once, in watching order
    media_files: Vec<PlaybackMediaFileResponse>,
    /// The TV Show Episodes in the Library before and after it, which the Player plays next
    #[schema(required = true)]
    previous_media_id: Option<MediaId>,
    #[schema(required = true)]
    next_media_id: Option<MediaId>,
}

/// A Media File the Player plays, with where its player streams it from.
#[derive(Debug, Serialize, ToSchema)]
struct PlaybackMediaFileResponse {
    media_file_id: MediaFileId,
    /// Its master playlist, with a token that works while the User's session lasts
    stream_url: String,
    parts: Vec<PlaybackPart>,
}

/// Returns what the Player plays for the Media: the Media Files that hold its Parts, in watching
/// order, each with the URL its player streams it from, and its texts in the signed-in User's
/// Locale.
#[utoipa::path(
    get,
    path = "/media/{media_id}/playback",
    params(("media_id" = MediaId, Path, description = "The Media's ID in WatchClub")),
    responses(
        (status = OK, body = PlaybackResponse),
        (status = NOT_FOUND, body = ErrorBody<GetPlaybackRequestError>, description = "The Media isn't in the Library"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn get_playback(
    State(db): State<Pool>,
    State(encryption_key): State<EncryptionKey>,
    session: CurrentSession,
    Path(media_id): Path<MediaId>,
) -> Result<Json<PlaybackResponse>, GetPlaybackRequestError> {
    let locale = session.user.preferences.locale;
    let playback = playback::get_playback(&db, media_id, locale).await?;
    Ok(Json(response(playback, &encryption_key, &session.token)))
}

/// Returns the User's master playlist of the Media File: the Qualities and Audio Tracks their
/// player can play, named in their Locale, with their Preferred Audio Track as the default.
#[utoipa::path(
    get,
    path = "/media-files/{media_file_id}/stream/main.m3u8",
    params(
        ("media_file_id" = MediaFileId, Path, description = "The Media File's ID"),
        ("token" = String, Query, description = "The stream token of the Playback's `stream_url`"),
    ),
    responses(
        (status = OK, body = String, content_type = "application/vnd.apple.mpegurl"),
        (status = UNAUTHORIZED, description = "The token isn't this Media File's, or its session ended"),
        (status = NOT_FOUND, description = "There's no such Media File"),
    ),
)]
async fn get_master_playlist(
    State(db): State<Pool>,
    StreamUser(current_user): StreamUser,
    Path(media_file_id): Path<MediaFileId>,
    stream_token: StreamTokenOfRequest,
) -> Result<StreamResponse, StreamRequestError> {
    let playlist = playback::get_master_playlist(
        &db,
        media_file_id,
        &current_user.preferences,
        &stream_token.0,
    )
    .await?;
    Ok(StreamResponse(playlist))
}

/// Returns a file of the Media File's stream that every viewer shares: a media playlist, the header
/// of a stream or one of its segments, which ffmpeg makes the first time a player asks for it.
///
/// Its path is the one its playlist wrote, such as `video/{video_track}/720p/12.m4s`, and its query
/// string carries the stream token, as for the master playlist. A player that kept a playlist of a
/// file an import read again gets a 404, and reloads the stream.
async fn get_stream_file(
    State(streams): State<Streams>,
    _: StreamUser,
    Path((media_file_id, file)): Path<(MediaFileId, String)>,
    stream_token: StreamTokenOfRequest,
) -> Result<StreamResponse, StreamRequestError> {
    let file = streams
        .get_shared_file(media_file_id, &file, &stream_token.0)
        .await?;
    Ok(StreamResponse(file))
}

/// Returns what the Player plays, with a stream URL for each Media File: its master playlist, with
/// a stream token for the User's session.
fn response(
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
        previous_media_id: playback.previous_media_id,
        next_media_id: playback.next_media_id,
    }
}

/// The stream token of the request, which the files it answers with write into their URLs so that
/// the player sends it back.
struct StreamTokenOfRequest(String);

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for StreamTokenOfRequest {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        state: &S,
    ) -> Result<Self, Response> {
        #[derive(serde::Deserialize)]
        struct TokenQuery {
            token: String,
        }

        let query = axum::extract::Query::<TokenQuery>::from_request_parts(parts, state)
            .await
            .map_err(|_| ApiError::Unauthorized.into_response())?;
        Ok(Self(query.0.token))
    }
}

/// A file of a stream, with its type, which players read as they go.
struct StreamResponse(StreamFile);

impl IntoResponse for StreamResponse {
    fn into_response(self) -> Response {
        let content_type = HeaderValue::from_static(self.0.content_type);
        (
            [(header::CONTENT_TYPE, content_type)],
            Body::from(self.0.bytes),
        )
            .into_response()
    }
}

/// The failures of a request for what the Player plays.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum GetPlaybackRequestError {
    #[error("no such Media in the Library")]
    NotInLibrary,
    #[error(transparent)]
    #[serde(skip)]
    Internal(#[from] anyhow::Error),
}

impl From<GetPlaybackError> for GetPlaybackRequestError {
    fn from(error: GetPlaybackError) -> Self {
        match error {
            GetPlaybackError::NotInLibrary => Self::NotInLibrary,
            GetPlaybackError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for GetPlaybackRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NotInLibrary => StatusCode::NOT_FOUND,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}

/// The failures of a request for a file of a stream, which answer without a body: players show
/// their own error, and only the status tells them what to do.
#[derive(Debug, thiserror::Error)]
enum StreamRequestError {
    #[error("no such file in the stream")]
    NotFound,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

impl From<StreamError> for StreamRequestError {
    fn from(error: StreamError) -> Self {
        match error {
            StreamError::NotFound => Self::NotFound,
            StreamError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for StreamRequestError {
    fn into_response(self) -> Response {
        match self {
            // A playlist a player kept after an import read its file again, so it reloads the
            // stream rather than reporting an error
            Self::NotFound => StatusCode::NOT_FOUND.into_response(),
            Self::Internal(error) => ApiError::from(error).into_response(),
        }
    }
}
