//! The WatchClub instance: its name, which the Instance Administrator changes, whether it's set up yet,
//! and Setup, where its first visitor creates the Instance Administrator.

use std::sync::Arc;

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
    auth::{InstanceAdministrator, SessionCookie},
    domain::accounts::{
        instance_administrator::{self, CreateInstanceAdministratorError},
        instance_name::{self, InstanceName, ParseInstanceNameError},
        preferences::Locale,
        users::{Password, Username},
    },
    error::{self, ApiError, ErrorBody},
    routes::{
        Json,
        me::CurrentUserResponse,
        users::{ApiPasswordError, ApiUsernameError},
    },
};

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::new()
        .routes(routes!(get_instance, rename_instance))
        .routes(routes!(create_instance_administrator))
}

/// Returns the information apps need about the WatchClub instance, which they read before signing
/// in too.
#[utoipa::path(get, path = "/instance", responses((status = OK, body = GetInstanceResponse)))]
async fn get_instance(
    State(context): State<AppContext>,
) -> Result<Json<GetInstanceResponse>, ApiError> {
    let name = instance_name::get(&context.db).await?;
    let needs_setup = !instance_administrator::exists(&context.db).await?;
    Ok(Json(GetInstanceResponse {
        name,
        version: env!("CARGO_PKG_VERSION"),
        needs_setup,
        web_sentry_dsn: context.apps_sentry.web_dsn,
        mobile_sentry_dsn: context.apps_sentry.mobile_dsn,
        sentry_environment: context.apps_sentry.environment,
    }))
}

/// The information apps need about the WatchClub instance, which they read before signing in too.
#[derive(Serialize, ToSchema)]
#[schema(as = Instance)]
struct GetInstanceResponse {
    /// The Instance Name, which the Instance Administrator chooses
    name: String,
    /// The server's version
    version: &'static str,
    /// Whether Setup still has to create the Instance Administrator
    needs_setup: bool,
    /// The Sentry DSN the web app reports its errors to, or null when it reports none
    #[schema(value_type = Option<String>, required = true)]
    web_sentry_dsn: Option<Arc<str>>,
    /// The Sentry DSN the mobile apps report their crashes and errors to, or null when they report
    /// none
    #[schema(value_type = Option<String>, required = true)]
    mobile_sentry_dsn: Option<Arc<str>>,
    /// The environment the apps' Sentry reports name, as the server's do, such as `production`
    #[schema(value_type = String)]
    sentry_environment: Arc<str>,
}

/// Changes the Instance Name.
#[utoipa::path(
    patch,
    path = "/instance",
    request_body = RenameInstanceRequest,
    responses(
        (status = NO_CONTENT, description = "Renamed"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody<RenameInstanceRequestError>, description = "The name is blank or too long"),
    ),
    security(("session_cookie" = ["instance_administrator"]), ("session_token" = ["instance_administrator"])),
)]
async fn rename_instance(
    State(context): State<AppContext>,
    _: InstanceAdministrator,
    Json(request): Json<RenameInstanceRequest>,
) -> Result<StatusCode, RenameInstanceRequestError> {
    let name = InstanceName::parse(&request.name)?;
    instance_name::change(&context, name).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The new Instance Name.
#[derive(Deserialize, ToSchema)]
#[schema(as = NewInstanceName)]
struct RenameInstanceRequest {
    /// 1 to 30 characters, without the spaces around it
    name: String,
}

/// The failures of a request to change the Instance Name.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum RenameInstanceRequestError {
    /// Nothing but spaces
    #[error("the name is empty")]
    NameEmpty,
    #[error("the name is longer than {max} characters")]
    NameTooLong { max: usize },
    #[error(transparent)]
    #[serde(skip)]
    Internal(#[from] anyhow::Error),
}

impl From<ParseInstanceNameError> for RenameInstanceRequestError {
    fn from(error: ParseInstanceNameError) -> Self {
        match error {
            ParseInstanceNameError::Empty => Self::NameEmpty,
            ParseInstanceNameError::TooLong { max } => Self::NameTooLong { max },
        }
    }
}

impl IntoResponse for RenameInstanceRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NameEmpty | Self::NameTooLong { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}

/// Creates the Instance Administrator and signs the browser in as them.
#[utoipa::path(
    post,
    path = "/instance/administrator",
    request_body = CreateInstanceAdministratorRequest,
    responses(
        (status = CREATED, body = CurrentUserResponse, description = "Created, and signed in with the session cookie"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody<CreateInstanceAdministratorRequestError>, description = "WatchClub already has its Instance Administrator, or the username or password breaks the rules"),
    ),
)]
async fn create_instance_administrator(
    State(context): State<AppContext>,
    cookie: SessionCookie,
    Json(request): Json<CreateInstanceAdministratorRequest>,
) -> Result<
    (StatusCode, CookieJar, Json<CurrentUserResponse>),
    CreateInstanceAdministratorRequestError,
> {
    let CreateInstanceAdministratorRequest {
        username,
        password,
        locale,
    } = request;
    let username = Username::parse(&username).map_err(ApiUsernameError::from)?;
    let password = Password::parse(password).map_err(ApiPasswordError::from)?;
    let (user, token) =
        instance_administrator::create(&context, username, password, locale).await?;
    Ok((StatusCode::CREATED, cookie.set(&token), Json(user.into())))
}

/// The Instance Administrator that Setup creates.
#[derive(Deserialize, ToSchema)]
#[schema(as = NewInstanceAdministrator)]
struct CreateInstanceAdministratorRequest {
    username: String,
    #[schema(value_type = String)]
    password: SecretString,
    /// The Locale of the visitor's browser
    locale: Locale,
}

/// The failures of a request to create the Instance Administrator.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum CreateInstanceAdministratorRequestError {
    #[error(transparent)]
    InvalidUsername {
        #[from]
        reason: ApiUsernameError,
    },
    #[error(transparent)]
    InvalidPassword {
        #[from]
        reason: ApiPasswordError,
    },
    #[error("WatchClub already has its Instance Administrator")]
    InstanceAdministratorAlreadyExists,
    #[error(transparent)]
    #[serde(skip)]
    Internal(#[from] anyhow::Error),
}

impl From<CreateInstanceAdministratorError> for CreateInstanceAdministratorRequestError {
    fn from(error: CreateInstanceAdministratorError) -> Self {
        match error {
            CreateInstanceAdministratorError::AlreadyExists => {
                Self::InstanceAdministratorAlreadyExists
            }
            CreateInstanceAdministratorError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for CreateInstanceAdministratorRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::InvalidUsername { .. }
            | Self::InvalidPassword { .. }
            | Self::InstanceAdministratorAlreadyExists => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}
