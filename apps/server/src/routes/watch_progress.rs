//! Watch Progress: what the signed-in User watched of a Content's Media, and marking it as watched
//! or not, with how the API sends them.

use std::collections::HashMap;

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
    db::Pool,
    domain::{
        accounts::users::CurrentUser,
        contents::{ContentId, MediaId},
        watch_progress::{self, MarkError, MediaWatchProgress, WatchedScope},
    },
    error::{self, ApiError, ErrorBody},
    routes::{Json, Path},
};

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::new()
        .routes(routes!(get_watch_progress_by_media))
        .routes(routes!(mark_watched))
}

/// Returns the signed-in User's progress in each Media of the Content they started, by Media ID,
/// such as a TV Show's Episodes. It leaves out those they didn't start, so a Content that isn't
/// saved has none.
#[utoipa::path(
    get,
    path = "/contents/{content_id}/watch-progress",
    params(("content_id" = ContentId, Path, description = "The Content's ID in WatchClub")),
    responses((status = OK, body = HashMap<MediaId, MediaWatchProgress>, description = "The User's progress, by Media ID")),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn get_watch_progress_by_media(
    State(db): State<Pool>,
    current_user: CurrentUser,
    Path(content_id): Path<ContentId>,
) -> Result<Json<HashMap<MediaId, MediaWatchProgress>>, ApiError> {
    let progress_by_media =
        watch_progress::progress_by_media(&db, current_user.id, content_id).await?;
    Ok(Json(progress_by_media))
}

/// Marks a Content, one of its seasons or one of its Media as watched or not by the signed-in User.
/// Marking as watched leaves out the TV Show Episodes that aren't released, and succeeds even when
/// that leaves nothing to change.
#[utoipa::path(
    put,
    path = "/contents/{content_id}/watched",
    params(("content_id" = ContentId, Path, description = "The Content's ID in WatchClub")),
    request_body = MarkWatchedBody,
    responses(
        (status = NO_CONTENT, description = "What the scope names is watched, or not"),
        (status = NOT_FOUND, body = ErrorBody<MarkWatchedRequestError>, description = "There's no such Content, or it doesn't have the season or the Media"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn mark_watched(
    State(context): State<AppContext>,
    current_user: CurrentUser,
    Path(content_id): Path<ContentId>,
    Json(body): Json<MarkWatchedBody>,
) -> Result<StatusCode, MarkWatchedRequestError> {
    watch_progress::mark(
        &context,
        current_user.id,
        content_id,
        body.scope,
        body.is_watched,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// What to mark in a Content, and how.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = WatchedMark)]
struct MarkWatchedBody {
    /// Whether to mark it as watched, or as not watched
    is_watched: bool,
    scope: WatchedScope,
}

/// The failures of a request to mark a Content as watched or not.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum MarkWatchedRequestError {
    #[error("no such Content, season or Media")]
    NotFound,
    #[error(transparent)]
    #[serde(skip)]
    Internal(anyhow::Error),
}

impl From<MarkError> for MarkWatchedRequestError {
    fn from(error: MarkError) -> Self {
        match error {
            MarkError::NotFound => Self::NotFound,
            MarkError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for MarkWatchedRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}
