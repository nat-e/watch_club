//! Signing in and out. The web app signs in with a session cookie, which its scripts can't read;
//! the mobile apps get a token to send in their `Authorization` header instead.

use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use axum_extra::extract::CookieJar;
use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    AppContext,
    auth::SessionCookie,
    domain::accounts::{
        sessions::{self, SessionToken, SignInError},
        users::CurrentUser,
    },
    error::{self, ApiError, ErrorBody},
    routes::{Json, me::CurrentUserResponse},
};

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::new()
        .routes(routes!(login))
        .routes(routes!(login_token))
        .routes(routes!(logout))
}

/// Signs the browser in with a session cookie.
#[utoipa::path(
    post,
    path = "/auth/login",
    request_body = LoginRequest,
    responses(
        (status = OK, body = CurrentUserResponse, description = "Signed in with the session cookie"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody<LoginRequestError>, description = "Wrong username or password"),
    ),
)]
async fn login(
    State(context): State<AppContext>,
    cookie: SessionCookie,
    Json(credentials): Json<LoginRequest>,
) -> Result<(CookieJar, Json<CurrentUserResponse>), LoginRequestError> {
    let (user, token) =
        sessions::sign_in(&context, &credentials.username, credentials.password).await?;
    Ok((cookie.set(&token), Json(user.into())))
}

/// A username and password to sign in with.
#[derive(Deserialize, ToSchema)]
#[schema(as = Credentials)]
struct LoginRequest {
    username: String,
    #[schema(value_type = String)]
    password: SecretString,
}

/// The failures of a request to sign in.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum LoginRequestError {
    #[error("wrong username or password")]
    WrongCredentials,
    #[error(transparent)]
    #[serde(skip)]
    Internal(#[from] anyhow::Error),
}

impl From<SignInError> for LoginRequestError {
    fn from(error: SignInError) -> Self {
        match error {
            SignInError::WrongCredentials => Self::WrongCredentials,
            SignInError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for LoginRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::WrongCredentials => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}

/// Signs a mobile app in, and returns the token it sends with every request.
#[utoipa::path(
    post,
    path = "/auth/login/token",
    request_body = LoginRequest,
    responses(
        (status = CREATED, body = AppSessionResponse),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody<LoginRequestError>, description = "Wrong username or password"),
    ),
)]
async fn login_token(
    State(context): State<AppContext>,
    Json(credentials): Json<LoginRequest>,
) -> Result<(StatusCode, Json<AppSessionResponse>), LoginRequestError> {
    let (user, token) =
        sessions::sign_in(&context, &credentials.username, credentials.password).await?;
    Ok((
        StatusCode::CREATED,
        Json(AppSessionResponse::new(user, &token)),
    ))
}

/// The session token a mobile app signed in with, and its User.
#[derive(Serialize, ToSchema)]
#[schema(as = AppSession)]
pub(super) struct AppSessionResponse {
    /// The token to send as `Authorization: Bearer <token>`
    token: String,
    user: CurrentUserResponse,
}

impl AppSessionResponse {
    pub(super) fn new(user: CurrentUser, token: &SessionToken) -> Self {
        Self {
            token: token.encode(),
            user: user.into(),
        }
    }
}

/// Signs out the browser or app the request comes from. Succeeds when it's signed out already.
#[utoipa::path(
    post,
    path = "/auth/logout",
    responses((status = NO_CONTENT, description = "Signed out, and the session cookie removed")),
    security((), ("session_cookie" = []), ("session_token" = [])),
)]
async fn logout(
    State(context): State<AppContext>,
    token: Option<SessionToken>,
    cookie: SessionCookie,
) -> Result<(StatusCode, CookieJar), ApiError> {
    if let Some(token) = token {
        sessions::sign_out(&context, &token).await?;
    }
    Ok((StatusCode::NO_CONTENT, cookie.remove()))
}
