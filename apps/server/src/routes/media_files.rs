//! The Media Browser, where the Instance Administrator looks through every Media File and fixes
//! them, with how the API takes and sends it.

use std::{collections::BTreeSet, num::NonZeroU32};

use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, OpenApi, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    AppContext,
    auth::InstanceAdministrator,
    db::Pool,
    domain::{
        contents::MediaId,
        library::media_files::{
            self, MatchByHandError, MediaFileId, MediaFilePage, MediaFileQuery, MediaFileSort,
            RemoveMediaFileError, SortDirection,
        },
        sources::SourceId,
    },
    error::{self, ApiError, ErrorBody},
    routes::{Json, Path, Query},
};

/// Returns the Media Browser's endpoints, which only the Instance Administrator calls, with the
/// schemas their parameters use.
pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::with_openapi(MediaFileSchemas::openapi())
        .routes(routes!(list_media_files))
        .routes(routes!(remove_media_file))
        .routes(routes!(match_media_file))
}

/// The schemas that only the Media Browser's parameters use, such as `MediaFileSort`. Without
/// them, the OpenAPI document refers to a `MediaFileSort` it lacks, and the apps' client has no
/// such type.
// TODO: remove once utoipa adds the schemas of parameters to the document, as it does those of
// request bodies and responses: https://github.com/juhaku/utoipa/issues/1165
#[derive(OpenApi)]
#[openapi(components(schemas(MediaFileSort, SortDirection)))]
struct MediaFileSchemas;

/// Returns a page of 20 Media Files of every Source, Unmatched ones included, that match every
/// filter, in the sort's order, with their texts in the Instance Administrator's Locale.
#[utoipa::path(
    get,
    path = "/media-files",
    params(MediaFilesParams),
    responses((status = OK, body = MediaFilePage)),
    security(("session_cookie" = ["instance_administrator"]), ("session_token" = ["instance_administrator"])),
)]
async fn list_media_files(
    State(db): State<Pool>,
    InstanceAdministrator(administrator): InstanceAdministrator,
    Query(params): Query<MediaFilesParams>,
) -> Result<Json<MediaFilePage>, ApiError> {
    let query = MediaFileQuery {
        search: params.search,
        source_id: params.source_id,
        only_unmatched: params.unmatched,
        sort: params.sort,
        direction: params
            .direction
            .unwrap_or_else(|| params.sort.first_direction()),
    };
    let page = params.page.unwrap_or(NonZeroU32::MIN);
    let locale = administrator.preferences.locale;
    let page = media_files::list(&db, &query, page, locale).await?;
    Ok(Json(page))
}

/// What the Media Browser shows, and its page. A filter left out keeps every file.
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct MediaFilesParams {
    /// Keeps the files that have every word in their path or their Content's title in the
    /// Instance Administrator's Locale, in any order, whatever the case and accents
    #[serde(default)]
    search: String,
    /// Keeps the Source's files
    source_id: Option<SourceId>,
    /// Keeps the Unmatched files
    #[serde(default)]
    unmatched: bool,
    /// Added by default
    #[serde(default)]
    sort: MediaFileSort,
    /// The newest first for Added, and A to Z for Title, by default
    direction: Option<SortDirection>,
    /// From 1, the default. Past the last page, the last page
    #[param(value_type = Option<u32>, minimum = 1)]
    page: Option<NonZeroU32>,
}

/// Matches the Media File by hand: it holds the first Part of each Media in place of its Parts,
/// and no Media leaves it Unmatched. Later imports keep them.
#[utoipa::path(
    put,
    path = "/media-files/{id}/media",
    params(("id" = MediaFileId, Path, description = "The Media File's ID")),
    request_body = MediaFileMediaBody,
    responses(
        (status = NO_CONTENT, description = "Matched"),
        (status = NOT_FOUND, body = ErrorBody<MatchMediaFileRequestError>, description = "There's no such Media File"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody<MatchMediaFileRequestError>, description = "A Media doesn't exist, isn't of the Media Type of the file's Source, or is another Content's than the others"),
    ),
    security(("session_cookie" = ["instance_administrator"]), ("session_token" = ["instance_administrator"])),
)]
async fn match_media_file(
    State(context): State<AppContext>,
    _: InstanceAdministrator,
    Path(id): Path<MediaFileId>,
    Json(body): Json<MediaFileMediaBody>,
) -> Result<StatusCode, MatchMediaFileRequestError> {
    media_files::match_by_hand(&context, id, &body.media_ids).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The Media a Media File holds the first Part of.
#[derive(Deserialize, ToSchema)]
#[schema(as = MediaFileMedia)]
struct MediaFileMediaBody {
    /// Of one Content, whose Media are of the Media Type of the file's Source, such as two TV Show
    /// Episodes. None leaves the file Unmatched
    media_ids: BTreeSet<MediaId>,
}

/// Removes the Media File from WatchClub, with its tracks and Subtitle Files. Its file stays on
/// disk, and the next Media Import of its Source brings it back, and matches it again.
#[utoipa::path(
    delete,
    path = "/media-files/{id}",
    params(("id" = MediaFileId, Path, description = "The Media File's ID")),
    responses(
        (status = NO_CONTENT, description = "Removed"),
        (status = NOT_FOUND, body = ErrorBody<RemoveMediaFileRequestError>, description = "There's no such Media File"),
    ),
    security(("session_cookie" = ["instance_administrator"]), ("session_token" = ["instance_administrator"])),
)]
async fn remove_media_file(
    State(context): State<AppContext>,
    _: InstanceAdministrator,
    Path(id): Path<MediaFileId>,
) -> Result<StatusCode, RemoveMediaFileRequestError> {
    media_files::delete_media_file(&context, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The failures of a request to match a Media File by hand.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum MatchMediaFileRequestError {
    #[error("no such Media File")]
    NotFound,
    #[error("a Media doesn't suit the Media File")]
    UnsuitableMedia,
    #[error(transparent)]
    #[serde(skip)]
    Internal(#[from] anyhow::Error),
}

impl From<MatchByHandError> for MatchMediaFileRequestError {
    fn from(error: MatchByHandError) -> Self {
        match error {
            MatchByHandError::MediaFileNotFound => Self::NotFound,
            MatchByHandError::UnsuitableMedia => Self::UnsuitableMedia,
            MatchByHandError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for MatchMediaFileRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::UnsuitableMedia => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}

/// The failures of a request to remove a Media File.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum RemoveMediaFileRequestError {
    #[error("no such Media File")]
    NotFound,
    #[error(transparent)]
    #[serde(skip)]
    Internal(#[from] anyhow::Error),
}

impl From<RemoveMediaFileError> for RemoveMediaFileRequestError {
    fn from(error: RemoveMediaFileError) -> Self {
        match error {
            RemoveMediaFileError::MediaFileNotFound => Self::NotFound,
            RemoveMediaFileError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for RemoveMediaFileRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}
