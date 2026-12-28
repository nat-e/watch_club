//! Downloads: the files of a Media that Users can save to their device, and the files themselves, as
//! they are on disk.
//!
//! A download runs in the browser, on a phone too, which sends no session token. So its URL carries
//! a stream token, as those of the files that players read do.

use std::{
    io::{self, ErrorKind},
    path::Path as FilePath,
};

use axum::{
    body::Body,
    extract::State,
    http::{
        HeaderMap, HeaderValue, Method, Request, StatusCode,
        header::{CACHE_CONTROL, CONTENT_DISPOSITION, ETAG, IF_RANGE, LAST_MODIFIED, RANGE},
    },
    response::{IntoResponse, Response},
};
use futures_util::{TryStreamExt, stream};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Serialize;
use tokio_util::sync::CancellationToken;
use tower_http::services::ServeFile;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    AppContext,
    auth::{self, CurrentSession, StreamRequest},
    domain::{
        contents::MediaId,
        kindles::{self, KindleRefusal},
        library::{
            media_files::{self, DownloadDetails, DownloadPart, DownloadableFile, MediaFileId},
            tracks::Definition,
        },
    },
    error::{self, ApiError, ErrorBody},
    routes::{Binary, Json, Path},
};

/// The bytes to encode in a header's UTF-8 value: every one but letters, digits and these, which
/// RFC 8187 allows as they are
const ENCODED_IN_HEADER: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::new()
        .routes(routes!(list_downloads))
        .routes(routes!(download_media_file))
}

/// Returns the files that hold a Part of the Media, one at least, by Part, then the best videos
/// first. With several, the app asks which one to download.
#[utoipa::path(
    get,
    path = "/media/{media_id}/downloads",
    params(("media_id" = MediaId, Path, description = "The Media's ID")),
    responses(
        (status = OK, body = Vec<DownloadResponse>),
        (status = NOT_FOUND, body = ErrorBody<DownloadRequestError>, description = "The Media isn't in the Library"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn list_downloads(
    State(context): State<AppContext>,
    session: CurrentSession,
    Path(media_id): Path<MediaId>,
) -> Result<Json<Vec<DownloadResponse>>, DownloadRequestError> {
    let files = media_files::list_downloadable_files(&context.db, media_id).await?;
    if files.is_empty() {
        return Err(DownloadRequestError::NotInLibrary);
    }

    let session_id = session.token.id();
    let downloads = files
        .into_iter()
        .map(|file| {
            let token =
                auth::mint_stream_token(&context.encryption_key, session_id, file.media_file_id);
            DownloadResponse::new(file, &token)
        })
        .collect();
    Ok(Json(downloads))
}

/// A file to download, with what tells it from the others that hold the Media.
#[derive(Serialize, ToSchema)]
#[schema(as = Download)]
struct DownloadResponse {
    media_file_id: MediaFileId,
    /// The Parts of the Media it holds, in order, or none when the Library has only one Part of it
    parts: Vec<DownloadPart>,
    /// Without its folders
    file_name: String,
    /// In bytes
    size: i64,
    #[serde(flatten)]
    details: DownloadDetailsResponse,
    /// The path to download it from, with a stream token that works while the session lasts
    download_url: String,
}

/// What tells a file from the others that hold the same Media, by what it is.
#[derive(Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[schema(as = DownloadDetails)]
enum DownloadDetailsResponse {
    Video {
        definition: Definition,
        /// In any HDR format, such as HDR10 or Dolby Vision
        is_hdr: bool,
        /// Each once, in the file's order, as BCP 47 tags such as `fr-CA`, without commentaries and
        /// audio descriptions
        audio_languages: Vec<String>,
    },
    Ebook {
        /// Its extension, such as `epub`
        format: String,
        /// The reason it can't be sent to a Kindle, or null when it can, once the Instance has a mail
        /// server
        #[schema(required = true)]
        kindle_refusal: Option<KindleRefusal>,
    },
}

impl DownloadResponse {
    fn new(file: DownloadableFile, token: &str) -> Self {
        let DownloadableFile {
            media_file_id,
            parts,
            file_name,
            size,
            details,
        } = file;
        let details = match details {
            DownloadDetails::Video {
                definition,
                is_hdr,
                audio_languages,
            } => DownloadDetailsResponse::Video {
                definition,
                is_hdr,
                audio_languages,
            },
            DownloadDetails::Ebook { format } => {
                let size = u64::try_from(size).expect("the table's check refuses negative sizes");
                let kindle_refusal = kindles::check_file(&format, size).err();
                DownloadDetailsResponse::Ebook {
                    format,
                    kindle_refusal,
                }
            }
        };
        Self {
            media_file_id,
            parts,
            file_name,
            size,
            details,
            download_url: format!("/api/media-files/{media_file_id}/download?token={token}"),
        }
    }
}

/// Sends the Media File as it is on disk, for a browser to save under its own name. A
/// `Range` resumes an interrupted download, and `HEAD` gives the headers alone.
#[utoipa::path(
    get,
    path = "/media-files/{media_file_id}/download",
    params(
        ("media_file_id" = MediaFileId, Path, description = "The Media File's ID"),
        ("token" = String, Query, description = "The stream token of the Download's `download_url`"),
        ("Range" = Option<String>, Header, nullable = false, description = "The bytes to send, such as `bytes=1000-`. Several ranges send the whole file"),
        ("If-Range" = Option<String>, Header, nullable = false, description = "The `ETag` or `Last-Modified` that the file must still have for `Range` to apply. Otherwise, the whole file is sent"),
    ),
    responses(
        (status = OK, body = inline(Binary), content_type = "application/octet-stream", description = "The whole file, with the type of its format"),
        (status = PARTIAL_CONTENT, body = inline(Binary), content_type = "application/octet-stream", description = "The bytes that `Range` asks for"),
        (status = NOT_MODIFIED, description = "The file is still the one that `If-None-Match` or `If-Modified-Since` names"),
        (status = UNAUTHORIZED, description = "The token isn't this Media File's, or its session ended"),
        (status = NOT_FOUND, body = ErrorBody<DownloadRequestError>, description = "No such Media File holds a Part of a Media, or its file is gone from disk"),
        (status = PRECONDITION_FAILED, description = "The file doesn't match `If-Match` or `If-Unmodified-Since`"),
        (status = RANGE_NOT_SATISFIABLE, description = "The file ends before the `Range`"),
    ),
)]
async fn download_media_file(
    State(context): State<AppContext>,
    stream: StreamRequest,
    method: Method,
    headers: HeaderMap,
) -> Result<Response, DownloadRequestError> {
    let media_file_id = stream.media_file_id;
    let path = media_files::get_file_path(&context.db, media_file_id)
        .await?
        .ok_or(DownloadRequestError::NotInLibrary)?;
    let mut response =
        serve_file(&path, &method, headers)
            .await
            .map_err(|error| match error.kind() {
                // Moved or deleted since the last import, or one of its folders is a file now
                ErrorKind::NotFound | ErrorKind::NotADirectory => {
                    DownloadRequestError::NotInLibrary
                }
                _ => DownloadRequestError::Internal(
                    // Without its path, which stays out of the logs and Sentry
                    anyhow::Error::new(error)
                        .context(format!("failed to open the Media File {media_file_id}")),
                ),
            })?;

    let cache_control = HeaderValue::from_static("private, no-cache");
    response.headers_mut().insert(CACHE_CONTROL, cache_control);
    let sends_file = matches!(
        response.status(),
        StatusCode::OK | StatusCode::PARTIAL_CONTENT
    );
    if !sends_file {
        return Ok(response);
    }
    let file_name = path.file_name().unwrap_or_default().to_string_lossy();
    response
        .headers_mut()
        .insert(CONTENT_DISPOSITION, attachment_named(&file_name));
    Ok(response.map(|body| fail_on_shutdown(body, context.shutdown)))
}

/// Answers a request for the file at the path, as its method, `Range` and preconditions ask.
async fn serve_file(
    path: &FilePath,
    method: &Method,
    mut headers: HeaderMap,
) -> io::Result<Response> {
    let if_range = headers.remove(IF_RANGE);
    let mut file = ServeFile::new(path).ignore_multi_range_requests(true);
    let request_with = |headers: HeaderMap| {
        let mut request = Request::new(Body::empty());
        *request.method_mut() = method.clone();
        *request.headers_mut() = headers;
        request
    };
    let response = file.try_call(request_with(headers.clone())).await?;

    // `ServeFile` ignores `If-Range`: a part of another file than the one it names would corrupt the
    // download, so the whole file goes instead, even when it ends before the range
    let used_range = matches!(
        response.status(),
        StatusCode::PARTIAL_CONTENT | StatusCode::RANGE_NOT_SATISFIABLE
    );
    let is_expected_file = if_range.is_none_or(|expected| {
        [ETAG, LAST_MODIFIED]
            .iter()
            .any(|validator| response.headers().get(validator) == Some(&expected))
    });
    if !used_range || is_expected_file {
        return Ok(response.map(Body::new));
    }

    headers.remove(RANGE);
    let whole_file = file.try_call(request_with(headers)).await?;
    Ok(whole_file.map(Body::new))
}

/// Returns the `Content-Disposition` that has a browser save the file under this name: in ASCII for
/// old browsers, where `_` stands for what a quoted name can't hold, then in UTF-8.
fn attachment_named(file_name: &str) -> HeaderValue {
    let ascii_name: String = file_name
        .chars()
        .map(|character| match character {
            '"' | '\\' | '%' => '_',
            ' '..='~' => character,
            _ => '_',
        })
        .collect();
    let utf8_name = utf8_percent_encode(file_name, ENCODED_IN_HEADER);
    HeaderValue::try_from(format!(
        "attachment; filename=\"{ascii_name}\"; filename*=UTF-8''{utf8_name}"
    ))
    .expect("both names are in visible ASCII and spaces")
}

/// Returns the body of a download, which fails once the server stops: it would otherwise wait for
/// the download to end. The browser sees it interrupted, and can resume it later.
fn fail_on_shutdown(body: Body, shutdown: CancellationToken) -> Body {
    let chunks = body.into_data_stream().map_err(io::Error::other);
    let chunks = stream::try_unfold((chunks, shutdown), |(mut chunks, shutdown)| async {
        let chunk = tokio::select! {
            biased;
            () = shutdown.cancelled() => Err(io::Error::other("the server is stopping")),
            chunk = chunks.try_next() => chunk,
        }?;
        Ok::<_, io::Error>(chunk.map(|chunk| (chunk, (chunks, shutdown))))
    });
    Body::from_stream(chunks)
}

/// The failures of a request about downloads: a Media's list of them, or a Media File's.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum DownloadRequestError {
    #[error("no such file in the Library")]
    NotInLibrary,
    #[error(transparent)]
    #[serde(skip)]
    Internal(#[from] anyhow::Error),
}

impl IntoResponse for DownloadRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NotInLibrary => StatusCode::NOT_FOUND,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_attachment_in_ascii_and_in_utf_8() {
        for (file_name, ascii_name, utf8_name) in [
            (
                "Example (2001).mkv",
                "Example (2001).mkv",
                "Example%20%282001%29.mkv",
            ),
            ("Adélie; 1.mkv", "Ad_lie; 1.mkv", "Ad%C3%A9lie%3B%201.mkv"),
            (
                "100% \"a\\b\".mkv",
                "100_ _a_b_.mkv",
                "100%25%20%22a%5Cb%22.mkv",
            ),
            (
                "a\r\nb\t'~_*.mkv",
                "a__b_'~_*.mkv",
                "a%0D%0Ab%09%27~_%2A.mkv",
            ),
        ] {
            assert_eq!(
                attachment_named(file_name),
                format!("attachment; filename=\"{ascii_name}\"; filename*=UTF-8''{utf8_name}"),
            );
        }
    }
}
