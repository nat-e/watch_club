//! App Sign-In Links, as the mobile app opens them: it asks who a link signs in, then signs them in
//! once they confirm. The web app creates them with `POST /api/me/app-sign-in-link`.
//!
//! Both endpoints take the token in the body, as reverse proxies log a request's address.

use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    AppContext,
    db::Pool,
    domain::accounts::app_sign_in_links::{self, AppSignInError},
    error::{self, ApiError, ErrorBody},
    routes::{Json, auth::AppSessionResponse},
};

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::new()
        .routes(routes!(check_app_sign_in_link))
        .routes(routes!(sign_in_with_link))
}

/// Returns who an App Sign-In Link signs in, for the app to show before it does. The link still works
/// after.
#[utoipa::path(
    post,
    path = "/app-sign-in/check",
    request_body = AppSignInRequest,
    responses((status = OK, body = AppSignInLinkCheck)),
)]
async fn check_app_sign_in_link(
    State(db): State<Pool>,
    Json(request): Json<AppSignInRequest>,
) -> Result<Json<AppSignInLinkCheck>, ApiError> {
    let username = app_sign_in_links::username(&db, request.token.expose_secret()).await?;
    Ok(Json(AppSignInLinkCheck { username }))
}

/// The App Sign-In Link that the mobile app opened.
#[derive(Deserialize, ToSchema)]
#[schema(as = AppSignIn)]
struct AppSignInRequest {
    /// The token in the App Sign-In Link
    #[schema(value_type = String)]
    token: SecretString,
}

/// Who an App Sign-In Link signs in.
#[derive(Serialize, ToSchema)]
struct AppSignInLinkCheck {
    /// The User's username, or null when the link no longer works: it expired, was used, replaced or
    /// cancelled, or never existed
    #[schema(required = true)]
    username: Option<String>,
}

/// Signs a mobile app in with an App Sign-In Link, which then stops working, and returns the token the
/// app sends with every request.
#[utoipa::path(
    post,
    path = "/app-sign-in",
    request_body = AppSignInRequest,
    responses(
        (status = CREATED, body = AppSessionResponse),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody<AppSignInRequestError>, description = "The link no longer works"),
    ),
)]
async fn sign_in_with_link(
    State(context): State<AppContext>,
    Json(request): Json<AppSignInRequest>,
) -> Result<(StatusCode, Json<AppSessionResponse>), AppSignInRequestError> {
    let (user, token) = app_sign_in_links::sign_in(&context, request.token.expose_secret()).await?;
    Ok((
        StatusCode::CREATED,
        Json(AppSessionResponse::new(user, &token)),
    ))
}

/// The failures of a request to sign in with an App Sign-In Link.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum AppSignInRequestError {
    /// The App Sign-In Link expired, was used, replaced or cancelled, or never existed
    #[error("the App Sign-In Link no longer works")]
    LinkNoLongerWorks,
    #[error(transparent)]
    #[serde(skip)]
    Internal(#[from] anyhow::Error),
}

impl From<AppSignInError> for AppSignInRequestError {
    fn from(error: AppSignInError) -> Self {
        match error {
            AppSignInError::LinkNoLongerWorks => Self::LinkNoLongerWorks,
            AppSignInError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for AppSignInRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::LinkNoLongerWorks => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}
