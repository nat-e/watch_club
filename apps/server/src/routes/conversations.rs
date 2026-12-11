//! Conversations: recommending a Content, the signed-in User's Inbox, and reading, posting in and
//! marking read the Conversations they're a Participant of, with how the API sends them.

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
        accounts::users::{CurrentUser, UserId, UserSummary},
        contents::ContentId,
        conversations::{
            self, Conversation, ConversationAccessError, ConversationId, ConversationSummary,
            Message, MessageId, MessageText, ParseMessageTextError, RecommendContentError,
        },
    },
    error::{self, ApiError, ErrorBody},
    routes::{Json, Path},
};

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::new()
        .routes(routes!(list_conversations, recommend_content))
        .routes(routes!(count_unread_conversations))
        .routes(routes!(list_recipients))
        .routes(routes!(get_conversation))
        .routes(routes!(post_message))
        .routes(routes!(mark_read))
}

/// Returns the signed-in User's Inbox: their Conversations, the one with the latest Message first,
/// with their Content's texts in the User's Locale.
#[utoipa::path(
    get,
    path = "/conversations",
    responses((status = OK, body = Vec<ConversationSummary>)),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn list_conversations(
    State(db): State<Pool>,
    current_user: CurrentUser,
) -> Result<Json<Vec<ConversationSummary>>, ApiError> {
    let locale = current_user.preferences.locale;
    let inbox = conversations::list_for_user(&db, current_user.id, locale).await?;
    Ok(Json(inbox))
}

/// Recommends a Content to other Users, which starts a Conversation with them, whose first Message
/// is the recommendation. Blank text counts as none.
#[utoipa::path(
    post,
    path = "/conversations",
    request_body = RecommendationRequest,
    responses(
        (status = CREATED, body = NewConversation),
        (status = NOT_FOUND, body = ErrorBody<RecommendContentRequestError>, description = "There's no such Content"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody<RecommendContentRequestError>, description = "No recipient besides the signed-in User, a recipient who isn't a User, or text that's too long"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn recommend_content(
    State(context): State<AppContext>,
    current_user: CurrentUser,
    Json(request): Json<RecommendationRequest>,
) -> Result<(StatusCode, Json<NewConversation>), RecommendContentRequestError> {
    let text = match request.text.as_deref().map(MessageText::parse) {
        None | Some(Err(ParseMessageTextError::Empty)) => None,
        Some(Ok(text)) => Some(text),
        Some(Err(ParseMessageTextError::TooLong { max })) => {
            return Err(RecommendContentRequestError::TextTooLong { max });
        }
    };
    let id = conversations::recommend_content(
        &context,
        current_user.id,
        request.content_id,
        &request.recipient_ids,
        text,
    )
    .await?;
    Ok((StatusCode::CREATED, Json(NewConversation { id })))
}

/// A Content to recommend, to whom, and why they'll love it.
#[derive(Deserialize, ToSchema)]
#[schema(as = Recommendation)]
struct RecommendationRequest {
    content_id: ContentId,
    /// The Users to recommend it to
    recipient_ids: Vec<UserId>,
    /// Up to 2,000 characters
    text: Option<String>,
}

/// The Conversation a recommendation started.
#[derive(Serialize, ToSchema)]
struct NewConversation {
    id: ConversationId,
}

/// Returns the number of the signed-in User's Conversations with Messages they haven't read, which
/// the link to the Inbox shows.
#[utoipa::path(
    get,
    path = "/conversations/unread-count",
    responses((status = OK, body = UnreadCount)),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn count_unread_conversations(
    State(db): State<Pool>,
    current_user: CurrentUser,
) -> Result<Json<UnreadCount>, ApiError> {
    let count = conversations::count_unread(&db, current_user.id).await?;
    Ok(Json(UnreadCount { count }))
}

/// The number of a User's Conversations with unread Messages.
#[derive(Debug, Serialize, ToSchema)]
struct UnreadCount {
    count: i64,
}

/// Returns the Users the signed-in User can recommend Content to: every other User, by Username.
#[utoipa::path(
    get,
    path = "/conversations/recipients",
    responses((status = OK, body = Vec<UserSummary>)),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn list_recipients(
    State(db): State<Pool>,
    current_user: CurrentUser,
) -> Result<Json<Vec<UserSummary>>, ApiError> {
    Ok(Json(
        conversations::list_recipients(&db, current_user.id).await?,
    ))
}

/// Returns the Conversation, with all its Messages and the signed-in User's read marker, if they're
/// one of its Participants. It doesn't mark it read: the web app loads it before it opens.
#[utoipa::path(
    get,
    path = "/conversations/{conversation_id}",
    params(("conversation_id" = ConversationId, Path, description = "The Conversation's ID")),
    responses(
        (status = OK, body = Conversation),
        (status = NOT_FOUND, body = ErrorBody<ConversationRequestError>, description = "There's no such Conversation, or the User isn't one of its Participants"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn get_conversation(
    State(db): State<Pool>,
    current_user: CurrentUser,
    Path(conversation_id): Path<ConversationId>,
) -> Result<Json<Conversation>, ConversationRequestError> {
    let locale = current_user.preferences.locale;
    let conversation = conversations::get(&db, current_user.id, conversation_id, locale).await?;
    Ok(Json(conversation))
}

/// Posts a Message in the Conversation, which the signed-in User has then read up to it.
#[utoipa::path(
    post,
    path = "/conversations/{conversation_id}/messages",
    params(("conversation_id" = ConversationId, Path, description = "The Conversation's ID")),
    request_body = NewMessageRequest,
    responses(
        (status = CREATED, body = Message),
        (status = NOT_FOUND, body = ErrorBody<PostMessageRequestError>, description = "There's no such Conversation, or the User isn't one of its Participants"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody<PostMessageRequestError>, description = "The text is blank or too long"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn post_message(
    State(context): State<AppContext>,
    current_user: CurrentUser,
    Path(conversation_id): Path<ConversationId>,
    Json(request): Json<NewMessageRequest>,
) -> Result<(StatusCode, Json<Message>), PostMessageRequestError> {
    let text = MessageText::parse(&request.text)?;
    let message =
        conversations::post_message(&context, current_user.id, conversation_id, text).await?;
    Ok((StatusCode::CREATED, Json(message)))
}

/// The text of a new Message.
#[derive(Deserialize, ToSchema)]
#[schema(as = NewMessage)]
struct NewMessageRequest {
    /// 1 to 2,000 characters, without the spaces around it
    text: String,
}

/// Marks the Conversation read up to the Message, for the signed-in User, unless they had read
/// further. Does nothing for a Message of another Conversation.
#[utoipa::path(
    put,
    path = "/conversations/{conversation_id}/read",
    params(("conversation_id" = ConversationId, Path, description = "The Conversation's ID")),
    request_body = ReadMarkerRequest,
    responses(
        (status = NO_CONTENT, description = "The User has read the Conversation up to the Message, or further"),
        (status = NOT_FOUND, body = ErrorBody<ConversationRequestError>, description = "There's no such Conversation, or the User isn't one of its Participants"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn mark_read(
    State(context): State<AppContext>,
    current_user: CurrentUser,
    Path(conversation_id): Path<ConversationId>,
    Json(request): Json<ReadMarkerRequest>,
) -> Result<StatusCode, ConversationRequestError> {
    conversations::mark_read(
        &context,
        current_user.id,
        conversation_id,
        request.message_id,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The last Message a User has read in a Conversation.
#[derive(Deserialize, ToSchema)]
#[schema(as = ReadMarker)]
struct ReadMarkerRequest {
    message_id: MessageId,
}

/// The failures of a request to recommend a Content.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum RecommendContentRequestError {
    #[error("no such Content")]
    ContentNotFound,
    /// No recipient besides the signed-in User
    #[error("no recipient")]
    NoRecipients,
    #[error("a recipient isn't a User")]
    UnknownRecipient,
    #[error("the text is longer than {max} characters")]
    TextTooLong { max: usize },
    #[error(transparent)]
    #[serde(skip)]
    Internal(anyhow::Error),
}

impl From<RecommendContentError> for RecommendContentRequestError {
    fn from(error: RecommendContentError) -> Self {
        match error {
            RecommendContentError::ContentNotFound => Self::ContentNotFound,
            RecommendContentError::NoRecipients => Self::NoRecipients,
            RecommendContentError::UnknownRecipient => Self::UnknownRecipient,
            RecommendContentError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for RecommendContentRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::ContentNotFound => StatusCode::NOT_FOUND,
            Self::NoRecipients | Self::UnknownRecipient | Self::TextTooLong { .. } => {
                StatusCode::UNPROCESSABLE_ENTITY
            }
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}

/// The failures of a request to read a Conversation or to mark it read.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum ConversationRequestError {
    /// No such Conversation, or the User isn't one of its Participants: the API doesn't tell which
    #[error("no such Conversation")]
    NotFound,
    #[error(transparent)]
    #[serde(skip)]
    Internal(anyhow::Error),
}

impl From<ConversationAccessError> for ConversationRequestError {
    fn from(error: ConversationAccessError) -> Self {
        match error {
            ConversationAccessError::NotFound => Self::NotFound,
            ConversationAccessError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for ConversationRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}

/// The failures of a request to post a Message.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum PostMessageRequestError {
    /// No such Conversation, or the User isn't one of its Participants: the API doesn't tell which
    #[error("no such Conversation")]
    NotFound,
    /// Nothing but spaces
    #[error("the text is empty")]
    TextEmpty,
    #[error("the text is longer than {max} characters")]
    TextTooLong { max: usize },
    #[error(transparent)]
    #[serde(skip)]
    Internal(anyhow::Error),
}

impl From<ConversationAccessError> for PostMessageRequestError {
    fn from(error: ConversationAccessError) -> Self {
        match error {
            ConversationAccessError::NotFound => Self::NotFound,
            ConversationAccessError::Internal(error) => Self::Internal(error),
        }
    }
}

impl From<ParseMessageTextError> for PostMessageRequestError {
    fn from(error: ParseMessageTextError) -> Self {
        match error {
            ParseMessageTextError::Empty => Self::TextEmpty,
            ParseMessageTextError::TooLong { max } => Self::TextTooLong { max },
        }
    }
}

impl IntoResponse for PostMessageRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::TextEmpty | Self::TextTooLong { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}
