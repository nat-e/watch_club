//! Playback: the Versions that Play can start a Media with, the HLS files that the Player's video
//! player streams, and the Thumbnails of the seek bars.

use axum::{
    body::Body,
    extract::State,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};
use tower_http::cors::{Any, CorsLayer};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    AppContext,
    auth::{self, CurrentSession, StreamRequest},
    db::Pool,
    domain::{
        accounts::{sessions::SessionId, users::CurrentUser},
        contents::MediaId,
        library::{media_files::MediaFileId, tracks::TrackId},
        playback::{
            self, GetPlaybackError, LastPlaying, PlayingTracks, StreamError, StreamFile,
            StreamTarget, Streams, Version,
        },
    },
    error::{self, ApiError, ErrorBody},
    routes::{Binary, Json, Path, Query},
    utils::encryption::EncryptionKey,
};

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::new()
        .routes(routes!(list_versions))
        .routes(routes!(get_thumbnails))
        .merge(stream_routes())
}

/// Returns the routes of the streams, which any origin can read.
fn stream_routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::new()
        .routes(routes!(get_master_playlist))
        // The files under a stream, whose paths hold slashes, which the OpenAPI document can't
        // describe: only players fetch them, by following the playlists
        .route(
            "/media-files/{media_file_id}/stream/{*file}",
            get(get_stream_file),
        )
        .routes(routes!(get_thumbnail_sheet))
        // A TV reads them from the page of WatchClub's receiver, which is on another origin. The
        // token in each URL protects them, and no cookie does
        .layer(CorsLayer::new().allow_origin(Any))
}

/// Returns the Versions of the Media, one at least: the Media Files that Play can start it with, the
/// one to suggest to the signed-in User first. With several, the app asks which one to play.
#[utoipa::path(
    get,
    path = "/media/{media_id}/versions",
    params(("media_id" = MediaId, Path, description = "The Media's ID")),
    responses(
        (status = OK, body = Vec<Version>),
        (status = NOT_FOUND, body = ErrorBody<PlayRequestError>, description = "The Media isn't in the Library, or no video holds it, as for a Book"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn list_versions(
    State(db): State<Pool>,
    current_user: CurrentUser,
    Path(media_id): Path<MediaId>,
) -> Result<Json<Vec<Version>>, PlayRequestError> {
    let versions = playback::list_versions(&db, current_user.id, media_id).await?;
    Ok(Json(versions))
}

/// The failures of a request about what plays: a Media's Versions, playing a Media File, or its
/// Thumbnails.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
pub(super) enum PlayRequestError {
    #[error("no such video in the Library")]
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

impl From<StreamError> for PlayRequestError {
    fn from(error: StreamError) -> Self {
        match error {
            StreamError::NotFound => Self::NotInLibrary,
            StreamError::Internal(error) => Self::Internal(error),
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

/// Returns the URL that this target streams the Media File from: its master playlist, with a stream
/// token that works while the session lasts.
pub(super) fn stream_url(
    encryption_key: &EncryptionKey,
    session_id: SessionId,
    media_file_id: MediaFileId,
    target: StreamTarget<'_>,
) -> String {
    let token = auth::mint_stream_token(encryption_key, session_id, media_file_id);
    let url = format!("/api/media-files/{media_file_id}/stream/main.m3u8?token={token}");
    // `MasterPlaylistParams` reads them back
    match target {
        StreamTarget::Player { last: None } => url,
        StreamTarget::Player { last: Some(last) } => {
            let PlayingTracks {
                audio_track_id,
                text_track_id,
            } = last.tracks;
            let audio = audio_track_id
                .map(|track_id| format!("&last_audio_track_id={track_id}"))
                .unwrap_or_default();
            let text = text_track_id
                .map(|track_id| format!("&last_text_track_id={track_id}"))
                .unwrap_or_default();
            format!(
                "{url}&last_media_file_id={}{audio}{text}",
                last.media_file_id
            )
        }
        StreamTarget::Tv { quality_name: None } => format!("{url}&for_tv=true"),
        StreamTarget::Tv {
            quality_name: Some(quality_name),
        } => format!("{url}&for_tv=true&quality={quality_name}"),
    }
}

/// Returns the URLs of the Media File's sheets of Thumbnails, in order, with a stream token that
/// works while the session lasts.
fn thumbnail_sheet_urls(
    encryption_key: &EncryptionKey,
    session_id: SessionId,
    media_file_id: MediaFileId,
    sheet_count: usize,
) -> Vec<String> {
    let token = auth::mint_stream_token(encryption_key, session_id, media_file_id);
    (0..sheet_count)
        .map(|sheet| {
            format!("/api/media-files/{media_file_id}/stream/thumbnails/{sheet}?token={token}")
        })
        .collect()
}

/// Returns the User's master playlist of the Media File: the Qualities, Audio Tracks and Text
/// Track Choices their player can play, named in their Locale. The defaults are the tracks in the
/// languages of the last Media File, when it's of the same Content, else their Preferred Audio Track
/// and Preferred Text Track.
#[utoipa::path(
    get,
    path = "/media-files/{media_file_id}/stream/main.m3u8",
    params(
        ("media_file_id" = MediaFileId, Path, description = "The Media File's ID"),
        ("token" = String, Query, description = "The stream token of the Playback's `stream_url`"),
        MasterPlaylistParams,
    ),
    responses(
        (status = OK, body = String, content_type = "application/vnd.apple.mpegurl"),
        (status = UNAUTHORIZED, description = "The token isn't this Media File's, or its session ended"),
        (status = NOT_FOUND, description = "There's no such Media File, or it has no video to play yet"),
    ),
)]
async fn get_master_playlist(
    State(db): State<Pool>,
    stream: StreamRequest,
    Query(params): Query<MasterPlaylistParams>,
) -> Result<StreamResponse, StreamFileError> {
    let target = if params.for_tv {
        StreamTarget::Tv {
            quality_name: params.quality.as_deref(),
        }
    } else {
        StreamTarget::Player {
            last: params.last_media_file_id.map(|media_file_id| LastPlaying {
                media_file_id,
                tracks: PlayingTracks {
                    audio_track_id: params.last_audio_track_id,
                    text_track_id: params.last_text_track_id,
                },
            }),
        }
    };
    let playlist = playback::get_master_playlist(
        &db,
        stream.media_file_id,
        &stream.user.preferences,
        target,
        &stream.token,
    )
    .await?;
    Ok(StreamResponse(playlist))
}

/// Where a master playlist plays: in a Player by default, which lists all the Qualities.
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct MasterPlaylistParams {
    /// Whether to only list the Qualities that TVs can play
    #[serde(default)]
    for_tv: bool,
    /// The one Quality to list on a TV, such as `720p`. When the Media File doesn't have it, the
    /// playlist lists them all
    quality: Option<String>,
    /// The Media File that the Player played before this one, whose languages it goes on in
    last_media_file_id: Option<MediaFileId>,
    /// The Audio Track that the last Media File played, or none for a video without sound,
    /// or when its player can't tell
    last_audio_track_id: Option<TrackId>,
    /// The Text Track that the last Media File showed, or none when subtitles were off
    last_text_track_id: Option<TrackId>,
}

/// Returns a file of the Media File's stream that every viewer shares: a media playlist, the header
/// of a stream, one of its segments or a subtitle segment, which ffmpeg makes the first time a
/// player asks for it.
///
/// Its path is the one its playlist wrote, such as `video/{video_track}/720p/12.m4s` or
/// `subtitles/{text_track}/0.vtt`, and its query string carries the stream token, as for the
/// master playlist. A player that kept a playlist of a file an import read again gets a 404, and
/// reloads the stream.
async fn get_stream_file(
    State(streams): State<Streams>,
    stream: StreamRequest,
    Path(path): Path<StreamFilePath>,
) -> Result<StreamResponse, StreamFileError> {
    let file = streams
        .get_shared_file(stream.media_file_id, &path.file, &stream.token)
        .await?;
    Ok(StreamResponse(file))
}

/// The file a stream request asks for, under the Media File's stream, such as
/// `video/{video_track}/720p/12.m4s`.
#[derive(Deserialize)]
struct StreamFilePath {
    file: String,
}

/// Returns the Media File's Thumbnails, the small pictures that seek bars show, or null until
/// they're made. Ask once per video played: other URLs would load the same sheets again.
#[utoipa::path(
    get,
    path = "/media-files/{media_file_id}/thumbnails",
    params(("media_file_id" = MediaFileId, Path, description = "The Media File's ID")),
    responses(
        (status = OK, body = Option<ThumbnailsResponse>),
        (status = NOT_FOUND, body = ErrorBody<PlayRequestError>, description = "There's no such video"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn get_thumbnails(
    State(context): State<AppContext>,
    session: CurrentSession,
    Path(media_file_id): Path<MediaFileId>,
) -> Result<Json<Option<ThumbnailsResponse>>, PlayRequestError> {
    let layout = context
        .thumbnails
        .get_layout(&context.db, media_file_id)
        .await?;
    Ok(Json(layout.map(|layout| ThumbnailsResponse {
        sheet_urls: thumbnail_sheet_urls(
            &context.encryption_key,
            session.token.id(),
            media_file_id,
            layout.sheet_count,
        ),
        interval_seconds: layout.interval.as_secs_f64(),
        columns: layout.columns,
        rows: layout.rows,
        width: layout.width,
        height: layout.height,
    })))
}

/// The Thumbnails of a Media File: sheets of them, one every `interval_seconds` of its video, in
/// reading order. The last ones can be past the video's end.
#[derive(Serialize, ToSchema)]
#[schema(as = Thumbnails)]
struct ThumbnailsResponse {
    /// With a stream token, as `stream_url` has
    sheet_urls: Vec<String>,
    /// The stretch of the video each Thumbnail stands for
    interval_seconds: f64,
    /// The Thumbnails in a row of a sheet
    columns: u32,
    /// The rows of a sheet
    rows: u32,
    /// Of one Thumbnail, in pixels
    width: u32,
    /// Of one Thumbnail, in pixels
    height: u32,
}

/// Returns a sheet of the Media File's Thumbnails.
#[utoipa::path(
    get,
    path = "/media-files/{media_file_id}/stream/thumbnails/{sheet}",
    params(
        ("media_file_id" = MediaFileId, Path, description = "The Media File's ID"),
        ("sheet" = usize, Path, description = "The sheet's number, from 0"),
        ("token" = String, Query, description = "The stream token of the Thumbnails' `sheet_urls`"),
    ),
    responses(
        (status = OK, body = inline(Binary), content_type = "image/webp"),
        (status = UNAUTHORIZED, description = "The token isn't this Media File's, or its session ended"),
        (status = NOT_FOUND, description = "There's no such video, or it has no such sheet"),
    ),
)]
async fn get_thumbnail_sheet(
    State(context): State<AppContext>,
    stream: StreamRequest,
    Path(path): Path<ThumbnailSheetPath>,
) -> Result<impl IntoResponse, StreamFileError> {
    let sheet = context
        .thumbnails
        .get_sheet(&context.db, stream.media_file_id, path.sheet)
        .await?;
    // A browser that plays the video again within a day loads it once. No shared cache keeps it, as
    // its URL is the User's
    let cache_control = [(header::CACHE_CONTROL, "private, max-age=86400")];
    Ok((cache_control, StreamResponse(sheet)))
}

/// The sheet of Thumbnails a request asks for, under the Media File's stream.
#[derive(Deserialize)]
struct ThumbnailSheetPath {
    sheet: usize,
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

/// The failures of a request for a file of a stream, which answer without a body: players show
/// their own error, and only the status tells them what to do.
struct StreamFileError(StreamError);

impl From<StreamError> for StreamFileError {
    fn from(error: StreamError) -> Self {
        Self(error)
    }
}

impl IntoResponse for StreamFileError {
    fn into_response(self) -> Response {
        match self.0 {
            // A playlist a player kept after an import read its file again, so it reloads the
            // stream rather than reporting an error
            StreamError::NotFound => StatusCode::NOT_FOUND.into_response(),
            StreamError::Internal(error) => ApiError::from(error).into_response(),
        }
    }
}
