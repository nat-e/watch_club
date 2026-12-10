//! Content Requests: what a Content's page offers the signed-in User, requesting it, and My
//! Requests, with how the API sends them.

use std::collections::HashMap;

use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    AppContext,
    db::Pool,
    domain::{
        accounts::users::CurrentUser,
        contents::ContentId,
        requests::{self, Availability, AvailabilityError, MyRequests, RequestContentError},
    },
    error::{self, ApiError, ErrorBody},
    routes::{Json, Path, Query},
};

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::new()
        .routes(routes!(get_availability_by_content))
        .routes(routes!(list_my_requests))
        .routes(routes!(request_content, stop_getting_notified))
        .routes(routes!(mark_my_requests_seen))
        .routes(routes!(count_unseen_requests))
}

/// Returns what each Content's Play or Request button offers the signed-in User, by Content ID:
/// Play once it's in the Library, Request while they can request it, or the Content Request Status
/// of the one they follow.
#[utoipa::path(
    get,
    path = "/contents/availability",
    params(AvailabilityParams),
    responses(
        (status = OK, body = HashMap<ContentId, Availability>, description = "What each Content offers, by Content ID"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody<GetAvailabilityByContentRequestError>, description = "One of the IDs is no Content's"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn get_availability_by_content(
    State(db): State<Pool>,
    current_user: CurrentUser,
    Query(params): Query<AvailabilityParams>,
) -> Result<Json<HashMap<ContentId, Availability>>, GetAvailabilityByContentRequestError> {
    if params.content_ids.len() > MAX_CONTENTS_PER_AVAILABILITY_CALL {
        return Err(GetAvailabilityByContentRequestError::TooManyContents);
    }

    let availabilities =
        requests::availability_by_content(&db, current_user.id, &params.content_ids).await?;
    Ok(Json(availabilities))
}

/// The Contents to read, which repeat the parameter, as Browse's filters do.
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct AvailabilityParams {
    /// The Contents' IDs in WatchClub, such as
    /// `content_ids=01a1f51d-b4d0-7612-b428-7d695b6a08c4&content_ids=…`
    #[param(max_items = 100)]
    content_ids: Vec<ContentId>,
}

// `max_items` above only takes a literal, so this keeps it in step with the limit, which the apps
// read from the document
const _: () = assert!(MAX_CONTENTS_PER_AVAILABILITY_CALL == 100);

/// The most Contents one call can ask the Availability of. The apps bundle what a screen shows
/// into one call, and the limit keeps its query and its URL short
const MAX_CONTENTS_PER_AVAILABILITY_CALL: usize = 100;

/// Returns My Requests: the Content Requests the signed-in User follows, with their Content's title
/// and poster in the User's Locale.
#[utoipa::path(
    get,
    path = "/me/requests",
    responses((status = OK, body = MyRequests)),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn list_my_requests(
    State(db): State<Pool>,
    current_user: CurrentUser,
) -> Result<Json<MyRequests>, ApiError> {
    let locale = current_user.preferences.locale;
    let my_requests = requests::list_for_user(&db, current_user.id, locale).await?;
    Ok(Json(my_requests))
}

/// Requests the Content for the signed-in User: Request Content, or Get Notified when somebody else
/// requested it already. Doing it again changes nothing.
#[utoipa::path(
    put,
    path = "/me/requests/{content_id}",
    params(("content_id" = ContentId, Path, description = "The Content's ID in WatchClub")),
    responses(
        (status = NO_CONTENT, description = "The User follows the Content's Content Request"),
        (status = NOT_FOUND, body = ErrorBody<RequestContentRequestError>, description = "There's no such Content"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody<RequestContentRequestError>, description = "The Content is in the Library, or its Content Type can't be requested yet"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn request_content(
    State(context): State<AppContext>,
    current_user: CurrentUser,
    Path(content_id): Path<ContentId>,
) -> Result<StatusCode, RequestContentRequestError> {
    requests::request_content(&context, current_user.id, content_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Stops getting notified about the Content's Content Request, which leaves the signed-in User's My
/// Requests. Does nothing when they don't follow it.
#[utoipa::path(
    delete,
    path = "/me/requests/{content_id}",
    params(("content_id" = ContentId, Path, description = "The Content's ID in WatchClub")),
    responses((status = NO_CONTENT, description = "The User doesn't follow the Content's Content Request")),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn stop_getting_notified(
    State(context): State<AppContext>,
    current_user: CurrentUser,
    Path(content_id): Path<ContentId>,
) -> Result<StatusCode, ApiError> {
    requests::stop_getting_notified(&context, current_user.id, content_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Saves that the signed-in User saw their Content Requests, which are no longer Unseen. My Requests
/// calls it when it opens.
#[utoipa::path(
    post,
    path = "/me/requests/seen",
    responses((status = NO_CONTENT, description = "None of the User's Content Requests is Unseen")),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn mark_my_requests_seen(
    State(context): State<AppContext>,
    current_user: CurrentUser,
) -> Result<StatusCode, ApiError> {
    requests::mark_content_requests_seen(&context, current_user.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Returns the number of the signed-in User's Unseen Content Requests, those they followed or that
/// completed since they last opened My Requests, which its link shows.
#[utoipa::path(
    get,
    path = "/me/requests/unseen-count",
    responses((status = OK, body = UnseenCount)),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn count_unseen_requests(
    State(db): State<Pool>,
    current_user: CurrentUser,
) -> Result<Json<UnseenCount>, ApiError> {
    let count = requests::count_unseen(&db, current_user.id).await?;
    Ok(Json(UnseenCount { count }))
}

/// The number of a User's Unseen Content Requests.
#[derive(Debug, Serialize, ToSchema)]
struct UnseenCount {
    count: i64,
}

/// The failures of a request for what some Contents offer.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum GetAvailabilityByContentRequestError {
    /// One of the IDs is no Content's, which only a bug in the app asks about: WatchClub never
    /// deletes a Content
    #[error("no such Content")]
    UnknownContent,
    /// More Contents than one call takes, which the API's 400 answers: the OpenAPI document gives
    /// the limit as the parameter's `maxItems`
    #[error("at most {MAX_CONTENTS_PER_AVAILABILITY_CALL} Contents at a time")]
    #[serde(skip)]
    TooManyContents,
    #[error(transparent)]
    #[serde(skip)]
    Internal(anyhow::Error),
}

impl From<AvailabilityError> for GetAvailabilityByContentRequestError {
    fn from(error: AvailabilityError) -> Self {
        match error {
            AvailabilityError::UnknownContent => Self::UnknownContent,
            AvailabilityError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for GetAvailabilityByContentRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::UnknownContent => StatusCode::UNPROCESSABLE_ENTITY,
            Self::TooManyContents => {
                return ApiError::InvalidRequest(self.to_string()).into_response();
            }
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}

/// The failures of a request to request a Content.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum RequestContentRequestError {
    #[error("no such Content")]
    NotFound,
    /// It's in the Library, or its Content Type can't be requested yet
    #[error("the Content can't be requested")]
    NotRequestable,
    #[error(transparent)]
    #[serde(skip)]
    Internal(anyhow::Error),
}

impl From<RequestContentError> for RequestContentRequestError {
    fn from(error: RequestContentError) -> Self {
        match error {
            RequestContentError::NotFound => Self::NotFound,
            RequestContentError::NotRequestable => Self::NotRequestable,
            RequestContentError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for RequestContentRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::NotRequestable => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}
