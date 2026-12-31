//! Content Requests: requesting a Content, and My Requests, with how the API sends them.

use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    AppContext,
    db::Pool,
    domain::{
        accounts::users::CurrentUser,
        contents::{ContentId, PosterContent},
        requests::{self, RequestContentError, RequestOnTheWay},
    },
    error::{self, ApiError, ErrorBody},
    routes::{
        Json, Path,
        posters::{self, PosterContentResponse},
    },
};

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::new()
        .routes(routes!(list_my_requests))
        .routes(routes!(request_content, stop_getting_notified))
        .routes(routes!(mark_my_requests_seen))
        .routes(routes!(count_unseen_requests))
}

/// The Content Requests the signed-in User follows, in My Requests.
#[derive(Serialize, ToSchema)]
#[schema(as = MyRequests)]
struct MyRequestsResponse {
    /// The Completed ones: the Unseen first, then the last completed first
    ready: Vec<ReadyRequestResponse>,
    /// The others: the Unseen first, then the last followed first
    on_the_way: Vec<RequestOnTheWay>,
}

/// A Completed Content Request that the signed-in User follows.
#[derive(Serialize, ToSchema)]
#[schema(as = ReadyRequest)]
struct ReadyRequestResponse {
    content: PosterContentResponse,
    /// Whether the User hasn't seen it in My Requests since they followed it, or since it completed
    is_unseen: bool,
}

/// Returns My Requests: the Content Requests the signed-in User follows, with their Content's texts
/// in the User's Locale, and who recommended the ready ones' to them.
#[utoipa::path(
    get,
    path = "/me/requests",
    responses((status = OK, body = MyRequestsResponse)),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn list_my_requests(
    State(db): State<Pool>,
    current_user: CurrentUser,
) -> Result<Json<MyRequestsResponse>, ApiError> {
    let locale = current_user.preferences.locale;
    let my_requests = requests::list_for_user(&db, current_user.id, locale).await?;

    let (ready_contents, are_unseen): (Vec<PosterContent>, Vec<bool>) = my_requests
        .ready
        .into_iter()
        .map(|request| (request.content, request.is_unseen))
        .unzip();
    let [ready_contents] =
        posters::add_recommenders(&db, current_user.id, [ready_contents]).await?;

    let ready = ready_contents
        .into_iter()
        .zip(are_unseen)
        .map(|(content, is_unseen)| ReadyRequestResponse { content, is_unseen })
        .collect();
    Ok(Json(MyRequestsResponse {
        ready,
        on_the_way: my_requests.on_the_way,
    }))
}

/// Requests the Content for the signed-in User: Request Content, or Get Notified when somebody else
/// requested it already. Doing it again changes nothing. Refuses a Content that no Source can
/// download, or that the Instance doesn't let Users request, even once somebody else requested it.
#[utoipa::path(
    put,
    path = "/me/requests/{content_id}",
    params(("content_id" = ContentId, Path, description = "The Content's ID in WatchClub")),
    responses(
        (status = NO_CONTENT, description = "The User follows the Content's Content Request"),
        (status = NOT_FOUND, body = ErrorBody<RequestContentRequestError>, description = "There's no such Content"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody<RequestContentRequestError>, description = "The Content is in the Library, no Source can download it, or the Instance doesn't let Users request it"),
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

/// The failures of a request to request a Content.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum RequestContentRequestError {
    #[error("no such Content")]
    NotFound,
    /// It's in the Library, no Source can download it, or the Instance doesn't let Users request it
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
