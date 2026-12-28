//! The signed-in User's Kindles: the User connects, changes and removes them, and sends the Library's
//! Books to them.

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
        kindles::{
            self, ConnectKindleError, InvalidKindleAddress, Kindle, KindleAddress, KindleId,
            KindleName, KindleRefusal, ParseKindleNameError, RemoveKindleError, SendBookError,
            UpdateKindleError,
        },
        library::media_files::MediaFileId,
        mail_server,
    },
    error::{self, ApiError, ErrorBody},
    routes::{Json, Path},
};

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::new()
        .routes(routes!(list_kindles, connect_kindle))
        .routes(routes!(update_kindle, remove_kindle))
        .routes(routes!(send_book_to_kindle))
}

/// Returns the signed-in User's Kindles, and the address that Books come from.
#[utoipa::path(
    get,
    path = "/me/kindles",
    responses((status = OK, body = ListKindlesResponse)),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn list_kindles(
    State(db): State<Pool>,
    current_user: CurrentUser,
) -> Result<Json<ListKindlesResponse>, ApiError> {
    let mail_server = mail_server::get(&db).await?;
    let kindles = kindles::list(&db, current_user.id).await?;
    Ok(Json(ListKindlesResponse {
        sender_address: mail_server.map(|server| server.sender_address.as_str().to_owned()),
        kindles: kindles.into_iter().map(KindleResponse::from).collect(),
    }))
}

/// What sending Books to Kindles needs.
#[derive(Serialize, ToSchema)]
#[schema(as = Kindles)]
struct ListKindlesResponse {
    /// The address that Books come from, which Users approve on Amazon. Null while the Instance has no
    /// mail server, so that nothing can be sent
    #[schema(required = true)]
    sender_address: Option<String>,
    /// The User's Kindles, oldest first
    kindles: Vec<KindleResponse>,
}

/// A Kindle that the signed-in User connected.
#[derive(Serialize, ToSchema)]
#[schema(as = Kindle)]
struct KindleResponse {
    id: KindleId,
    /// What tells it from the User's others
    name: String,
    /// The email address that Amazon gave it
    address: String,
}

impl From<Kindle> for KindleResponse {
    fn from(kindle: Kindle) -> Self {
        Self {
            id: kindle.id,
            name: kindle.name.as_str().to_owned(),
            address: kindle.address.as_str().to_owned(),
        }
    }
}

/// Connects a Kindle to the signed-in User's account.
#[utoipa::path(
    post,
    path = "/me/kindles",
    request_body = ConnectKindleRequest,
    responses(
        (status = CREATED, body = KindleResponse),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody<ConnectKindleRequestError>, description = "The address isn't a Kindle's, the User already connected it, or the name breaks the rules"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn connect_kindle(
    State(db): State<Pool>,
    current_user: CurrentUser,
    Json(request): Json<ConnectKindleRequest>,
) -> Result<(StatusCode, Json<KindleResponse>), ConnectKindleRequestError> {
    let address = KindleAddress::parse(&request.address)?;
    let name = match &request.name {
        Some(name) => KindleName::parse(name)?,
        None => KindleName::default(),
    };
    let kindle = kindles::connect(&db, current_user.id, name, address).await?;
    Ok((StatusCode::CREATED, Json(kindle.into())))
}

/// The Kindle to connect.
#[derive(Deserialize, ToSchema)]
#[schema(as = NewKindle)]
struct ConnectKindleRequest {
    /// The email address that Amazon gave it, which ends in `@kindle.com` or `@free.kindle.com`
    address: String,
    /// 1 to 30 characters, without the spaces around it, or null for `Kindle`
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required = true)]
    name: Option<String>,
}

/// The failures of a request to connect a Kindle.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum ConnectKindleRequestError {
    /// It isn't an email address, or not a Kindle's
    #[error("the address isn't a Kindle's")]
    AddressInvalid,
    /// Nothing but spaces
    #[error("the name is empty")]
    NameEmpty,
    #[error("the name is longer than {max} characters")]
    NameTooLong { max: usize },
    #[error("the User already connected a Kindle with this address")]
    AlreadyConnected,
    #[error(transparent)]
    #[serde(skip)]
    Internal(anyhow::Error),
}

impl From<InvalidKindleAddress> for ConnectKindleRequestError {
    fn from(InvalidKindleAddress: InvalidKindleAddress) -> Self {
        Self::AddressInvalid
    }
}

impl From<ParseKindleNameError> for ConnectKindleRequestError {
    fn from(error: ParseKindleNameError) -> Self {
        match error {
            ParseKindleNameError::Empty => Self::NameEmpty,
            ParseKindleNameError::TooLong { max } => Self::NameTooLong { max },
        }
    }
}

impl From<ConnectKindleError> for ConnectKindleRequestError {
    fn from(error: ConnectKindleError) -> Self {
        match error {
            ConnectKindleError::AlreadyConnected => Self::AlreadyConnected,
            ConnectKindleError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for ConnectKindleRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::AddressInvalid
            | Self::NameEmpty
            | Self::NameTooLong { .. }
            | Self::AlreadyConnected => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}

/// Changes the name and the address of the signed-in User's Kindle.
#[utoipa::path(
    put,
    path = "/me/kindles/{id}",
    params(("id" = KindleId, Path, description = "The Kindle's ID")),
    request_body = UpdateKindleRequest,
    responses(
        (status = NO_CONTENT, description = "Changed"),
        (status = NOT_FOUND, body = ErrorBody<UpdateKindleRequestError>, description = "The User has no such Kindle"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody<UpdateKindleRequestError>, description = "The address isn't a Kindle's, another Kindle of the User has it, or the name breaks the rules"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn update_kindle(
    State(db): State<Pool>,
    current_user: CurrentUser,
    Path(id): Path<KindleId>,
    Json(request): Json<UpdateKindleRequest>,
) -> Result<StatusCode, UpdateKindleRequestError> {
    let kindle = Kindle {
        id,
        name: KindleName::parse(&request.name)?,
        address: KindleAddress::parse(&request.address)?,
    };
    kindles::update(&db, current_user.id, &kindle).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The new name and address of a Kindle.
#[derive(Deserialize, ToSchema)]
#[schema(as = KindleUpdate)]
struct UpdateKindleRequest {
    /// The email address that Amazon gave it, which ends in `@kindle.com` or `@free.kindle.com`
    address: String,
    /// 1 to 30 characters, without the spaces around it
    name: String,
}

/// The failures of a request to change a Kindle.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum UpdateKindleRequestError {
    /// There's no such Kindle, or it's another User's
    #[error("the User has no such Kindle")]
    NotFound,
    /// It isn't an email address, or not a Kindle's
    #[error("the address isn't a Kindle's")]
    AddressInvalid,
    /// Nothing but spaces
    #[error("the name is empty")]
    NameEmpty,
    #[error("the name is longer than {max} characters")]
    NameTooLong { max: usize },
    #[error("another Kindle of the User has this address")]
    AlreadyConnected,
    #[error(transparent)]
    #[serde(skip)]
    Internal(anyhow::Error),
}

impl From<InvalidKindleAddress> for UpdateKindleRequestError {
    fn from(InvalidKindleAddress: InvalidKindleAddress) -> Self {
        Self::AddressInvalid
    }
}

impl From<ParseKindleNameError> for UpdateKindleRequestError {
    fn from(error: ParseKindleNameError) -> Self {
        match error {
            ParseKindleNameError::Empty => Self::NameEmpty,
            ParseKindleNameError::TooLong { max } => Self::NameTooLong { max },
        }
    }
}

impl From<UpdateKindleError> for UpdateKindleRequestError {
    fn from(error: UpdateKindleError) -> Self {
        match error {
            UpdateKindleError::NotFound => Self::NotFound,
            UpdateKindleError::AlreadyConnected => Self::AlreadyConnected,
            UpdateKindleError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for UpdateKindleRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::AddressInvalid
            | Self::NameEmpty
            | Self::NameTooLong { .. }
            | Self::AlreadyConnected => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}

/// Removes the signed-in User's Kindle. It keeps the Books it got.
#[utoipa::path(
    delete,
    path = "/me/kindles/{id}",
    params(("id" = KindleId, Path, description = "The Kindle's ID")),
    responses(
        (status = NO_CONTENT, description = "Removed"),
        (status = NOT_FOUND, body = ErrorBody<RemoveKindleRequestError>, description = "The User has no such Kindle"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn remove_kindle(
    State(db): State<Pool>,
    current_user: CurrentUser,
    Path(id): Path<KindleId>,
) -> Result<StatusCode, RemoveKindleRequestError> {
    kindles::remove(&db, current_user.id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The failures of a request to remove a Kindle.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum RemoveKindleRequestError {
    /// There's no such Kindle, or it's another User's
    #[error("the User has no such Kindle")]
    NotFound,
    #[error(transparent)]
    #[serde(skip)]
    Internal(anyhow::Error),
}

impl From<RemoveKindleError> for RemoveKindleRequestError {
    fn from(error: RemoveKindleError) -> Self {
        match error {
            RemoveKindleError::NotFound => Self::NotFound,
            RemoveKindleError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for RemoveKindleRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}

/// Emails an ebook to the signed-in User's Kindle, as it is on disk. Answers once the mail server
/// accepts the email, which can take minutes: Amazon never tells whether the Book then arrives.
#[utoipa::path(
    post,
    path = "/me/kindles/{id}/books",
    params(("id" = KindleId, Path, description = "The Kindle's ID")),
    request_body = SendBookRequest,
    responses(
        (status = NO_CONTENT, description = "Sent"),
        (status = NOT_FOUND, body = ErrorBody<SendBookRequestError>, description = "The User has no such Kindle, or the file isn't in the Library or on disk any more"),
        (status = CONFLICT, body = ErrorBody<SendBookRequestError>, description = "The Instance has no mail server"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody<SendBookRequestError>, description = "Kindles don't take this format, or the file is too large for them or for the mail server"),
        (status = BAD_GATEWAY, body = ErrorBody<SendBookRequestError>, description = "The mail server didn't take the email"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn send_book_to_kindle(
    State(context): State<AppContext>,
    current_user: CurrentUser,
    Path(id): Path<KindleId>,
    Json(request): Json<SendBookRequest>,
) -> Result<StatusCode, SendBookRequestError> {
    kindles::send_book(&context, current_user.id, id, request.media_file_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The Book to send to a Kindle.
#[derive(Deserialize, ToSchema)]
#[schema(as = BookToSend)]
struct SendBookRequest {
    /// The ebook, one of the Book's downloads
    media_file_id: MediaFileId,
}

/// The failures of a request to send a Book to a Kindle.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum SendBookRequestError {
    /// There's no such Kindle, or it's another User's
    #[error("the User has no such Kindle")]
    KindleNotFound,
    /// There's no such Media File, it holds nothing, or its file is gone from disk
    #[error("no such file in the Library")]
    NotInLibrary,
    #[error("a Kindle only takes EPUB and PDF files")]
    UnsupportedFormat,
    /// Larger than Amazon takes, or than the mail server does
    #[error("the file is too large to email to a Kindle")]
    TooLarge,
    #[error("the Instance has no mail server")]
    MailServerNotSetUp,
    /// It's down, or refuses WatchClub or the email. Trying again can work
    #[error("the mail server failed to take the email")]
    MailServerFailed,
    #[error(transparent)]
    #[serde(skip)]
    Internal(anyhow::Error),
}

impl From<SendBookError> for SendBookRequestError {
    fn from(error: SendBookError) -> Self {
        match error {
            SendBookError::KindleNotFound => Self::KindleNotFound,
            SendBookError::NotInLibrary => Self::NotInLibrary,
            SendBookError::Refused(KindleRefusal::UnsupportedFormat) => Self::UnsupportedFormat,
            SendBookError::Refused(KindleRefusal::TooLarge) => Self::TooLarge,
            SendBookError::MailServerNotSetUp => Self::MailServerNotSetUp,
            SendBookError::MailServerFailed => Self::MailServerFailed,
            SendBookError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for SendBookRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::KindleNotFound | Self::NotInLibrary => StatusCode::NOT_FOUND,
            Self::UnsupportedFormat | Self::TooLarge => StatusCode::UNPROCESSABLE_ENTITY,
            Self::MailServerNotSetUp => StatusCode::CONFLICT,
            Self::MailServerFailed => StatusCode::BAD_GATEWAY,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}
