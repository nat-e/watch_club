//! The mail server that WatchClub sends emails through, which the Instance Administrator sets up and
//! turns off.

use std::num::NonZeroU16;

use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    AppContext,
    auth::InstanceAdministrator,
    db::Pool,
    domain::mail_server::{
        self, EmailAddress, EmptyMailHost, EnteredCredentials, InvalidEmailAddress, MailHost,
        MailSecurity, MailServer, MailServerSettings, SetUpMailServerError,
    },
    error::{self, ApiError, ErrorBody},
    routes::Json,
};

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::new().routes(routes!(
        get_mail_server,
        set_up_mail_server,
        turn_off_mail_server
    ))
}

/// Returns the mail server's settings, without its password, or null until it's set up.
#[utoipa::path(
    get,
    path = "/instance/mail-server",
    responses((status = OK, body = Option<MailServerResponse>)),
    security(("session_cookie" = ["instance_administrator"]), ("session_token" = ["instance_administrator"])),
)]
async fn get_mail_server(
    State(db): State<Pool>,
    _: InstanceAdministrator,
) -> Result<Json<Option<MailServerResponse>>, ApiError> {
    let mail_server = mail_server::get(&db).await?;
    Ok(Json(mail_server.map(MailServerResponse::from)))
}

/// The settings of the mail server, without its password.
#[derive(Serialize, ToSchema)]
#[schema(as = MailServer)]
struct MailServerResponse {
    /// The address the emails come from
    sender_address: String,
    host: String,
    #[schema(value_type = u16, minimum = 1)]
    port: NonZeroU16,
    security: MailSecurity,
    /// The username WatchClub signs in with, or null when it doesn't sign in
    #[schema(required = true)]
    username: Option<String>,
}

impl From<MailServer> for MailServerResponse {
    fn from(mail_server: MailServer) -> Self {
        Self {
            sender_address: mail_server.sender_address.as_str().to_owned(),
            host: mail_server.host.as_str().to_owned(),
            port: mail_server.port,
            security: mail_server.security,
            username: mail_server.username,
        }
    }
}

/// Connects to the mail server and signs in, then saves its settings, in place of the last ones. It
/// sends no email, so it can't tell whether the mail server takes the sender address.
#[utoipa::path(
    put,
    path = "/instance/mail-server",
    request_body = MailServerSettingsBody,
    responses(
        (status = NO_CONTENT, description = "Saved"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody<SetUpMailServerRequestError>, description = "A setting is invalid, or the mail server didn't answer or refused to sign WatchClub in. Nothing was saved"),
    ),
    security(("session_cookie" = ["instance_administrator"]), ("session_token" = ["instance_administrator"])),
)]
async fn set_up_mail_server(
    State(context): State<AppContext>,
    _: InstanceAdministrator,
    Json(body): Json<MailServerSettingsBody>,
) -> Result<StatusCode, SetUpMailServerRequestError> {
    let settings = MailServerSettings {
        sender_address: EmailAddress::parse(&body.sender_address)?,
        host: MailHost::parse(&body.host)?,
        port: body.port,
        security: body.security,
        credentials: body.credentials.map(|credentials| EnteredCredentials {
            username: credentials.username,
            password: credentials.password,
        }),
    };
    mail_server::set_up(&context, settings).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The settings that the Instance Administrator enters for the mail server.
#[derive(Deserialize, ToSchema)]
#[schema(as = MailServerSettings)]
struct MailServerSettingsBody {
    /// The address the emails come from
    sender_address: String,
    /// Such as `smtp.example.com`
    host: String,
    #[schema(value_type = u16, minimum = 1)]
    port: NonZeroU16,
    security: MailSecurity,
    /// Null when the mail server takes emails without signing in
    // Required even though it can be null, so that leaving it out doesn't clear it
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required = true)]
    credentials: Option<CredentialsBody>,
}

/// The username and password that WatchClub signs in to the mail server with.
#[derive(Deserialize, ToSchema)]
#[schema(as = MailServerCredentials)]
struct CredentialsBody {
    username: String,
    /// The first ones need it. Leaving it out keeps the saved one
    #[schema(value_type = Option<String>)]
    password: Option<SecretString>,
}

/// The failures of a request to set up the mail server.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum SetUpMailServerRequestError {
    #[error("the sender address isn't an email address")]
    SenderAddressInvalid,
    /// Nothing but spaces
    #[error("the host is empty")]
    HostEmpty,
    /// There's a username without a password, and none is saved
    #[error("the password is missing")]
    PasswordRequired,
    /// Nothing answers at the host and port, or not as a mail server with this security does
    #[error("the connection to the mail server failed")]
    ConnectionFailed,
    /// The mail server refuses the username and password, or WatchClub can't decrypt the saved
    /// password
    #[error("the mail server refused the username and password")]
    CredentialsRefused,
    #[error(transparent)]
    #[serde(skip)]
    Internal(anyhow::Error),
}

impl From<InvalidEmailAddress> for SetUpMailServerRequestError {
    fn from(InvalidEmailAddress: InvalidEmailAddress) -> Self {
        Self::SenderAddressInvalid
    }
}

impl From<EmptyMailHost> for SetUpMailServerRequestError {
    fn from(EmptyMailHost: EmptyMailHost) -> Self {
        Self::HostEmpty
    }
}

impl From<SetUpMailServerError> for SetUpMailServerRequestError {
    fn from(error: SetUpMailServerError) -> Self {
        match error {
            SetUpMailServerError::PasswordRequired => Self::PasswordRequired,
            SetUpMailServerError::ConnectionFailed => Self::ConnectionFailed,
            SetUpMailServerError::CredentialsRefused => Self::CredentialsRefused,
            SetUpMailServerError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for SetUpMailServerRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::SenderAddressInvalid
            | Self::HostEmpty
            | Self::PasswordRequired
            | Self::ConnectionFailed
            | Self::CredentialsRefused => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}

/// Forgets the mail server, so that nothing can be sent. The Users' Kindles stay.
#[utoipa::path(
    delete,
    path = "/instance/mail-server",
    responses((status = NO_CONTENT, description = "Turned off")),
    security(("session_cookie" = ["instance_administrator"]), ("session_token" = ["instance_administrator"])),
)]
async fn turn_off_mail_server(
    State(db): State<Pool>,
    _: InstanceAdministrator,
) -> Result<StatusCode, ApiError> {
    mail_server::turn_off(&db).await?;
    Ok(StatusCode::NO_CONTENT)
}
