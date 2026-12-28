//! Conversations: Users recommend Content to each other, and talk about it in their Inboxes.
//!
//! Recommending a Content starts a Conversation whose first Message is the recommendation, so
//! everything a Conversation holds is a Message, with one write path. Each Participant has a read
//! marker: the last Message they read. Messages get `UUIDv7` IDs, which sort in posting order, so
//! the Messages after a marker are unread. Unread counts are worked out when they're read.

use std::{
    collections::{HashMap, HashSet},
    fmt::{self, Display, Formatter},
};

use anyhow::Context;
use jiff::{Timestamp, civil::Date};
use serde::{Deserialize, Serialize};
use sqlx::types::Json;
use sqlx_otel::QueryAnnotateExt;
use tracing::Level;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    AppContext,
    db::Pool,
    domain::{
        accounts::{
            preferences::Locale,
            profile_pictures::ProfilePictureId,
            users::{UserId, UserSummary},
        },
        contents::{ContentId, ContentType, ExternalContentId, Image},
    },
};

/// The unique ID of a Conversation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(transparent)]
pub struct ConversationId(Uuid);

impl Display for ConversationId {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// The unique ID of a Message. A `UUIDv7`, so IDs sort in posting order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(transparent)]
pub struct MessageId(Uuid);

/// The text of a Message: 1 to 2,000 characters, without the spaces around it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageText(String);

impl MessageText {
    pub const MAX_LENGTH: usize = 2_000;

    /// Trims the text and checks it follows the rules.
    pub fn parse(text: &str) -> Result<Self, ParseMessageTextError> {
        let text = text.trim();
        let length = text.chars().count();
        if length == 0 {
            return Err(ParseMessageTextError::Empty);
        }
        if length > Self::MAX_LENGTH {
            return Err(ParseMessageTextError::TooLong {
                max: Self::MAX_LENGTH,
            });
        }
        Ok(Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The reason a text can't be a Message's.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ParseMessageTextError {
    /// Nothing but spaces
    #[error("the text is empty")]
    Empty,
    #[error("the text is longer than {max} characters")]
    TooLong { max: usize },
}

/// The Content of a Conversation, with its texts in one Locale.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct RecommendedContent {
    pub id: ContentId,
    #[serde(flatten)]
    pub external_content_id: ExternalContentId,
    pub title: String,
    #[schema(required = true)]
    pub poster: Option<Image>,
    #[schema(required = true)]
    pub backdrop: Option<Image>,
    /// The day it came out, first aired or takes place
    #[schema(value_type = Option<String>, format = Date, required = true)]
    pub release_date: Option<Date>,
    /// The runtime of its Media, when it has only one, such as a Movie
    #[schema(required = true)]
    pub runtime_seconds: Option<i32>,
    /// The number of groups its Media are in, such as a TV Show's seasons
    pub media_group_count: i32,
}

/// Something a Participant posted: the recommendation, or text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct Message {
    pub id: MessageId,
    /// None once the User is deleted
    #[schema(required = true)]
    pub author: Option<UserSummary>,
    /// None for a recommendation without text
    #[schema(required = true)]
    pub text: Option<String>,
    #[schema(value_type = String, format = DateTime)]
    pub posted_at: Timestamp,
}

/// A Conversation, as the Inbox and the Content's page list it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct ConversationSummary {
    pub id: ConversationId,
    pub content: RecommendedContent,
    /// The User included, by Username
    pub participants: Vec<UserSummary>,
    /// Its first Message
    pub recommendation: Message,
    /// The recommendation, until somebody replies
    pub last_message: Message,
    /// The Messages by others after the User's read marker
    pub unread_message_count: i64,
}

/// A Conversation with all its Messages, as a Participant reads it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct Conversation {
    pub id: ConversationId,
    pub content: RecommendedContent,
    /// The User included, by Username
    pub participants: Vec<UserSummary>,
    /// In posting order: the first is the recommendation
    pub messages: Vec<Message>,
    /// The last Message the User has read, or None before they read any
    #[schema(required = true)]
    pub read_up_to: Option<MessageId>,
}

/// A recommendation that somebody else made to a User.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct ReceivedRecommendation {
    pub conversation_id: ConversationId,
    /// The Content's
    pub title: String,
    /// The Content's
    #[schema(required = true)]
    pub poster: Option<Image>,
    /// None once the User is deleted
    #[schema(required = true)]
    pub recommended_by: Option<UserSummary>,
    /// None for a recommendation without text
    #[schema(required = true)]
    pub text: Option<String>,
    #[schema(value_type = String, format = DateTime)]
    pub recommended_at: Timestamp,
}

/// The reason a recommendation failed.
#[derive(Debug, thiserror::Error)]
pub enum RecommendContentError {
    #[error("no such Content")]
    ContentNotFound,
    /// No recipient besides the sender
    #[error("no recipient")]
    NoRecipients,
    #[error("a recipient isn't a User")]
    UnknownRecipient,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// The reason a User can't read or change a Conversation.
#[derive(Debug, thiserror::Error)]
pub enum ConversationAccessError {
    /// No such Conversation, or the User isn't one of its Participants
    #[error("no such Conversation")]
    NotFound,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// Starts a Conversation about the Content between the sender and the recipients, whose first
/// Message is the recommendation, which the sender has read. The sender among the recipients, and
/// a recipient given twice, count once.
#[tracing::instrument(skip_all, fields(content.id = %content_id))]
pub async fn recommend_content(
    context: &AppContext,
    sender_id: UserId,
    content_id: ContentId,
    recipient_ids: &[UserId],
    text: Option<MessageText>,
) -> Result<ConversationId, RecommendContentError> {
    let db = &context.db;
    let recipient_ids: HashSet<UserId> = recipient_ids
        .iter()
        .copied()
        .filter(|recipient_id| *recipient_id != sender_id)
        .collect();
    if recipient_ids.is_empty() {
        return Err(RecommendContentError::NoRecipients);
    }
    let participant_ids: Vec<UserId> = [sender_id].into_iter().chain(recipient_ids).collect();

    // The foreign keys reject an unknown Content or recipient, rather than reading them first
    let mut transaction = db.begin().await.context("failed to start a transaction")?;
    let inserted = sqlx::query_scalar!(
        "INSERT INTO conversations (content_id) VALUES ($1) RETURNING id",
        content_id as ContentId,
    )
    .with_operation("INSERT", "conversations")
    .fetch_one(&mut transaction)
    .await;
    let conversation_id = match inserted {
        Err(sqlx::Error::Database(error)) if error.is_foreign_key_violation() => {
            return Err(RecommendContentError::ContentNotFound);
        }
        other => other.context("failed to create a Conversation")?,
    };

    let recommendation_id = sqlx::query_scalar!(
        r#"
        INSERT INTO messages (conversation_id, author_id, text)
        VALUES ($1, $2, $3)
        RETURNING id
        "#,
        conversation_id as ConversationId,
        sender_id as UserId,
        text.as_ref().map(MessageText::as_str),
    )
    .with_operation("INSERT", "messages")
    .fetch_one(&mut transaction)
    .await
    .context("failed to save a recommendation")?;

    // The sender has read their own recommendation
    let inserted = sqlx::query!(
        r#"
        INSERT INTO participants (conversation_id, user_id, last_read_message_id)
        SELECT $1, user_id, CASE WHEN user_id = $2 THEN $3::uuid END
        FROM unnest($4::uuid[]) AS user_id
        "#,
        conversation_id as ConversationId,
        sender_id as UserId,
        recommendation_id as MessageId,
        &participant_ids as &[UserId],
    )
    .with_operation("INSERT", "participants")
    .execute(&mut transaction)
    .await;
    match inserted {
        Err(sqlx::Error::Database(error))
            if error.constraint() == Some("participants_user_id_fkey") =>
        {
            return Err(RecommendContentError::UnknownRecipient);
        }
        other => other.context("failed to add a Conversation's Participants")?,
    };

    transaction
        .commit()
        .await
        .context("failed to start a Conversation")?;

    tracing::event!(
        name: "conversations.recommended",
        Level::INFO,
        conversation.id = %conversation_id,
        recipient.count = participant_ids.len() - 1,
        "recommended a Content",
    );
    Ok(conversation_id)
}

/// Returns the Users the sender can recommend Content to: every other User, by Username.
#[tracing::instrument(skip_all)]
pub async fn list_recipients(db: &Pool, sender_id: UserId) -> anyhow::Result<Vec<UserSummary>> {
    let recipients = sqlx::query_as!(
        UserSummary,
        r#"
        SELECT id, username, profile_picture_id
        FROM users
        WHERE id <> $1
        ORDER BY username
        "#,
        sender_id as UserId,
    )
    .with_operation("SELECT", "users")
    .fetch_all(db)
    .await
    .context("failed to list the Users a User can recommend Content to")?;
    Ok(recipients)
}

/// Returns the User's Inbox: their Conversations, the one with the latest Message first, with
/// their Content's texts in the Locale.
#[tracing::instrument(skip_all)]
pub async fn list_for_user(
    db: &Pool,
    user_id: UserId,
    locale: Locale,
) -> anyhow::Result<Vec<ConversationSummary>> {
    // The Content's and the Participants' parts are the same as in `get`
    let rows = sqlx::query!(
        r#"
        SELECT p.conversation_id, c.id AS content_id, c.content_type, c.main_external_id, l.title,
            l.poster, c.backdrop, c.release_date, media.runtime_seconds,
            media.group_count AS "media_group_count!",
            people.list AS "participants!: Json<Vec<UserSummary>>",
            recommendation.id AS "recommendation_id!: MessageId",
            recommendation.author_id AS "recommendation_author_id?: UserId",
            recommendation_author.username AS "recommendation_author_username?",
            recommendation_author.profile_picture_id AS "recommendation_author_picture_id?",
            recommendation.text AS "recommendation_text?",
            recommendation.inserted_at AS "recommendation_posted_at!",
            latest.id AS "latest_id!: MessageId",
            latest.author_id AS "latest_author_id?: UserId",
            latest_author.username AS "latest_author_username?",
            latest_author.profile_picture_id AS "latest_author_picture_id?",
            latest.text AS "latest_text?",
            latest.inserted_at AS "latest_posted_at!",
            unread.count AS "unread_message_count!"
        FROM participants p
        JOIN conversations cv ON cv.id = p.conversation_id
        JOIN contents c ON c.id = cv.content_id
        JOIN content_localizations l ON l.content_id = c.id AND l.locale = $2
        CROSS JOIN LATERAL (
            SELECT count(DISTINCT group_number)::integer AS group_count,
                -- A runtime only makes sense for the Content as a whole when it has one Media
                CASE WHEN count(*) = 1 THEN max(runtime_seconds) END AS runtime_seconds
            FROM media
            WHERE content_id = c.id
        ) media
        CROSS JOIN LATERAL (
            SELECT json_agg(json_build_object(
                'id', u.id, 'username', u.username, 'profile_picture_id', u.profile_picture_id
            ) ORDER BY u.username) AS list
            FROM participants everyone
            JOIN users u ON u.id = everyone.user_id
            WHERE everyone.conversation_id = p.conversation_id
        ) people
        CROSS JOIN LATERAL (
            SELECT id, author_id, text, inserted_at
            FROM messages
            WHERE conversation_id = p.conversation_id
            ORDER BY id
            LIMIT 1
        ) recommendation
        LEFT JOIN users recommendation_author ON recommendation_author.id = recommendation.author_id
        CROSS JOIN LATERAL (
            SELECT id, author_id, text, inserted_at
            FROM messages
            WHERE conversation_id = p.conversation_id
            ORDER BY id DESC
            LIMIT 1
        ) latest
        LEFT JOIN users latest_author ON latest_author.id = latest.author_id
        CROSS JOIN LATERAL (
            SELECT count(*) AS count
            FROM messages m
            WHERE m.conversation_id = p.conversation_id
                -- The nil UUID, before every Message, rather than an OR, so the index ranges on
                -- the ID
                AND m.id > coalesce(p.last_read_message_id, '00000000-0000-0000-0000-000000000000')
                AND m.author_id IS DISTINCT FROM p.user_id
        ) unread
        WHERE p.user_id = $1
        ORDER BY latest.id DESC
        "#,
        user_id as UserId,
        locale as Locale,
    )
    .with_operation("SELECT", "participants")
    .fetch_all(db)
    .await
    .context("failed to list a User's Conversations")?;

    rows.into_iter()
        .map(|row| {
            Ok(ConversationSummary {
                id: row.conversation_id,
                content: RecommendedContent {
                    id: row.content_id,
                    external_content_id: external_content_id(
                        row.content_type,
                        &row.main_external_id,
                    )?,
                    title: row.title,
                    poster: row.poster.map(|Json(poster)| poster),
                    backdrop: row.backdrop.map(|Json(backdrop)| backdrop),
                    release_date: row.release_date.map(jiff_sqlx::Date::to_jiff),
                    runtime_seconds: row.runtime_seconds,
                    media_group_count: row.media_group_count,
                },
                participants: row.participants.0,
                recommendation: Message {
                    id: row.recommendation_id,
                    author: author(
                        row.recommendation_author_id,
                        row.recommendation_author_username,
                        row.recommendation_author_picture_id,
                    ),
                    text: row.recommendation_text,
                    posted_at: row.recommendation_posted_at.to_jiff(),
                },
                last_message: Message {
                    id: row.latest_id,
                    author: author(
                        row.latest_author_id,
                        row.latest_author_username,
                        row.latest_author_picture_id,
                    ),
                    text: row.latest_text,
                    posted_at: row.latest_posted_at.to_jiff(),
                },
                unread_message_count: row.unread_message_count,
            })
        })
        .collect()
}

/// Returns the latest recommendations that other Users made to the User, the newest first, whatever
/// the replies since, with their Content's title and poster in the Locale. Those of deleted Users
/// stay.
#[tracing::instrument(skip_all)]
pub async fn latest_received_recommendations(
    db: &Pool,
    user_id: UserId,
    locale: Locale,
    limit: u32,
) -> anyhow::Result<Vec<ReceivedRecommendation>> {
    let rows = sqlx::query!(
        r#"
        SELECT p.conversation_id, l.title, l.poster, recommendation.author_id AS "author_id?: UserId",
            u.username AS "author_username?", u.profile_picture_id AS "author_picture_id?",
            recommendation.text AS "text?",
            recommendation.inserted_at AS "recommended_at!"
        FROM participants p
        JOIN conversations cv ON cv.id = p.conversation_id
        JOIN content_localizations l ON l.content_id = cv.content_id AND l.locale = $2
        CROSS JOIN LATERAL (
            SELECT id, author_id, text, inserted_at
            FROM messages
            WHERE conversation_id = p.conversation_id
            ORDER BY id
            LIMIT 1
        ) recommendation
        LEFT JOIN users u ON u.id = recommendation.author_id
        WHERE p.user_id = $1 AND recommendation.author_id IS DISTINCT FROM p.user_id
        ORDER BY recommendation.inserted_at DESC, recommendation.id DESC
        LIMIT $3
        "#,
        user_id as UserId,
        locale as Locale,
        i64::from(limit),
    )
    .with_operation("SELECT", "participants")
    .fetch_all(db)
    .await
    .context("failed to list the latest recommendations to a User")?;

    let recommendations = rows
        .into_iter()
        .map(|row| ReceivedRecommendation {
            conversation_id: row.conversation_id,
            title: row.title,
            poster: row.poster.map(|Json(poster)| poster),
            recommended_by: author(row.author_id, row.author_username, row.author_picture_id),
            text: row.text,
            recommended_at: row.recommended_at.to_jiff(),
        })
        .collect();
    Ok(recommendations)
}

/// Returns the other Users who recommended each of the Contents to the User, each once, the latest
/// recommendation first. Deleted Users, and Contents nobody recommended to them, are left out.
#[tracing::instrument(skip_all, fields(content.count = content_ids.len()))]
pub async fn recommenders_by_content(
    db: &Pool,
    user_id: UserId,
    content_ids: &[ContentId],
) -> anyhow::Result<HashMap<ContentId, Vec<UserSummary>>> {
    // A page of the Library and My Requests can be empty
    if content_ids.is_empty() {
        return Ok(HashMap::new());
    }

    // Only the Conversations the User is in, whose first Message is the recommendation. A deleted
    // User's has no author, which leaves it out
    let rows = sqlx::query!(
        r#"
        WITH latest_recommendations AS (
            SELECT DISTINCT ON (cv.content_id, recommendation.author_id)
                cv.content_id, recommendation.author_id, recommendation.id
            FROM conversations cv
            JOIN participants p ON p.conversation_id = cv.id AND p.user_id = $1
            CROSS JOIN LATERAL (
                SELECT id, author_id
                FROM messages
                WHERE conversation_id = cv.id
                ORDER BY id
                LIMIT 1
            ) recommendation
            WHERE cv.content_id = ANY($2) AND recommendation.author_id <> $1
            ORDER BY cv.content_id, recommendation.author_id, recommendation.id DESC
        )
        SELECT r.content_id, u.id, u.username, u.profile_picture_id
        FROM latest_recommendations r
        JOIN users u ON u.id = r.author_id
        ORDER BY r.id DESC
        "#,
        user_id as UserId,
        content_ids as &[ContentId],
    )
    .with_operation("SELECT", "conversations")
    .fetch_all(db)
    .await
    .context("failed to read who recommended some Contents to a User")?;

    let mut recommenders_by_content: HashMap<ContentId, Vec<UserSummary>> = HashMap::new();
    for row in rows {
        recommenders_by_content
            .entry(row.content_id)
            .or_default()
            .push(UserSummary {
                id: row.id,
                username: row.username,
                profile_picture_id: row.profile_picture_id,
            });
    }
    Ok(recommenders_by_content)
}

/// Returns the number of the User's Conversations with Messages they haven't read.
#[tracing::instrument(skip_all)]
pub async fn count_unread(db: &Pool, user_id: UserId) -> anyhow::Result<i64> {
    let count = sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "count!"
        FROM participants p
        WHERE p.user_id = $1
            AND EXISTS (
                SELECT FROM messages m
                WHERE m.conversation_id = p.conversation_id
                    -- As in `list_for_user`
                    AND m.id > coalesce(p.last_read_message_id, '00000000-0000-0000-0000-000000000000')
                    AND m.author_id IS DISTINCT FROM p.user_id
            )
        "#,
        user_id as UserId,
    )
    .with_operation("SELECT", "participants")
    .fetch_one(db)
    .await
    .context("failed to count a User's unread Conversations")?;
    Ok(count)
}

/// Returns the Conversation, with all its Messages and its Content's texts in the Locale, if the
/// User is one of its Participants.
#[tracing::instrument(skip_all, fields(conversation.id = %conversation_id))]
pub async fn get(
    db: &Pool,
    user_id: UserId,
    conversation_id: ConversationId,
    locale: Locale,
) -> Result<Conversation, ConversationAccessError> {
    // The Content's and the Participants' parts are the same as in `list_for_user`
    let row = sqlx::query!(
        r#"
        SELECT c.id AS content_id, c.content_type, c.main_external_id, l.title, l.poster,
            c.backdrop, c.release_date, media.runtime_seconds,
            media.group_count AS "media_group_count!",
            people.list AS "participants!: Json<Vec<UserSummary>>",
            p.last_read_message_id
        FROM participants p
        JOIN conversations cv ON cv.id = p.conversation_id
        JOIN contents c ON c.id = cv.content_id
        JOIN content_localizations l ON l.content_id = c.id AND l.locale = $3
        CROSS JOIN LATERAL (
            SELECT count(DISTINCT group_number)::integer AS group_count,
                -- A runtime only makes sense for the Content as a whole when it has one Media
                CASE WHEN count(*) = 1 THEN max(runtime_seconds) END AS runtime_seconds
            FROM media
            WHERE content_id = c.id
        ) media
        CROSS JOIN LATERAL (
            SELECT json_agg(json_build_object(
                'id', u.id, 'username', u.username, 'profile_picture_id', u.profile_picture_id
            ) ORDER BY u.username) AS list
            FROM participants everyone
            JOIN users u ON u.id = everyone.user_id
            WHERE everyone.conversation_id = p.conversation_id
        ) people
        WHERE p.conversation_id = $1 AND p.user_id = $2
        "#,
        conversation_id as ConversationId,
        user_id as UserId,
        locale as Locale,
    )
    .with_operation("SELECT", "participants")
    .fetch_optional(db)
    .await
    .context("failed to find a Conversation")?
    .ok_or(ConversationAccessError::NotFound)?;

    let messages = sqlx::query!(
        r#"
        SELECT m.id, m.author_id, u.username AS "author_username?",
            u.profile_picture_id AS "author_picture_id?", m.text, m.inserted_at
        FROM messages m
        LEFT JOIN users u ON u.id = m.author_id
        WHERE m.conversation_id = $1
        ORDER BY m.id
        "#,
        conversation_id as ConversationId,
    )
    .with_operation("SELECT", "messages")
    .fetch_all(db)
    .await
    .context("failed to list a Conversation's Messages")?
    .into_iter()
    .map(|message| Message {
        id: message.id,
        author: author(
            message.author_id,
            message.author_username,
            message.author_picture_id,
        ),
        text: message.text,
        posted_at: message.inserted_at.to_jiff(),
    })
    .collect();

    Ok(Conversation {
        id: conversation_id,
        content: RecommendedContent {
            id: row.content_id,
            external_content_id: external_content_id(row.content_type, &row.main_external_id)?,
            title: row.title,
            poster: row.poster.map(|Json(poster)| poster),
            backdrop: row.backdrop.map(|Json(backdrop)| backdrop),
            release_date: row.release_date.map(jiff_sqlx::Date::to_jiff),
            runtime_seconds: row.runtime_seconds,
            media_group_count: row.media_group_count,
        },
        participants: row.participants.0,
        messages,
        read_up_to: row.last_read_message_id,
    })
}

/// Posts a text Message, which its author has read.
#[tracing::instrument(skip_all, fields(conversation.id = %conversation_id))]
pub async fn post_message(
    context: &AppContext,
    author_id: UserId,
    conversation_id: ConversationId,
    text: MessageText,
) -> Result<Message, ConversationAccessError> {
    let db = &context.db;
    // Only a Participant's Message is saved, and it moves their marker, so their own Messages
    // never count as unread
    let row = sqlx::query!(
        r#"
        WITH message AS (
            INSERT INTO messages (conversation_id, author_id, text)
            SELECT conversation_id, user_id, $3
            FROM participants
            WHERE conversation_id = $1 AND user_id = $2
            RETURNING id, inserted_at
        ),
        marked AS (
            UPDATE participants p
            SET last_read_message_id = message.id
            FROM message
            WHERE p.conversation_id = $1 AND p.user_id = $2
                AND (p.last_read_message_id IS NULL OR p.last_read_message_id < message.id)
        )
        SELECT message.id AS "id!: MessageId", message.inserted_at AS "posted_at!", u.username,
            u.profile_picture_id
        FROM message
        JOIN users u ON u.id = $2
        "#,
        conversation_id as ConversationId,
        author_id as UserId,
        text.as_str(),
    )
    .with_operation("INSERT", "messages")
    .fetch_optional(db)
    .await
    .context("failed to post a Message")?
    .ok_or(ConversationAccessError::NotFound)?;

    Ok(Message {
        id: row.id,
        author: Some(UserSummary {
            id: author_id,
            username: row.username,
            profile_picture_id: row.profile_picture_id,
        }),
        text: Some(text.0),
        posted_at: row.posted_at.to_jiff(),
    })
}

/// Moves the User's read marker to the Message, unless it isn't in the Conversation or the marker
/// is already past it. The marker only moves forward, so two tabs can't move it back.
#[tracing::instrument(skip_all, fields(conversation.id = %conversation_id))]
pub async fn mark_read(
    context: &AppContext,
    user_id: UserId,
    conversation_id: ConversationId,
    message_id: MessageId,
) -> Result<(), ConversationAccessError> {
    let db = &context.db;
    let is_participant = sqlx::query_scalar!(
        r#"
        WITH marked AS (
            UPDATE participants
            SET last_read_message_id = $3
            WHERE conversation_id = $1 AND user_id = $2
                AND (last_read_message_id IS NULL OR last_read_message_id < $3)
                AND EXISTS (SELECT FROM messages WHERE conversation_id = $1 AND id = $3)
        )
        SELECT EXISTS (
            SELECT FROM participants WHERE conversation_id = $1 AND user_id = $2
        ) AS "is_participant!"
        "#,
        conversation_id as ConversationId,
        user_id as UserId,
        message_id as MessageId,
    )
    .with_operation("UPDATE", "participants")
    .fetch_one(db)
    .await
    .context("failed to move a read marker")?;

    if !is_participant {
        return Err(ConversationAccessError::NotFound);
    }
    Ok(())
}

/// Returns the External ID of a saved Content, from its type and main External ID.
fn external_content_id(
    content_type: ContentType,
    main_external_id: &str,
) -> anyhow::Result<ExternalContentId> {
    ExternalContentId::parse(content_type, main_external_id)
        .with_context(|| format!("a saved Content has the invalid External ID {main_external_id}"))
}

/// Returns a Message's author from its columns, or None once the User is deleted.
fn author(
    id: Option<UserId>,
    username: Option<String>,
    profile_picture_id: Option<ProfilePictureId>,
) -> Option<UserSummary> {
    Some(UserSummary {
        id: id?,
        username: username?,
        profile_picture_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_text_is_trimmed() {
        assert_eq!(
            MessageText::parse("  Watch it!\n").unwrap().as_str(),
            "Watch it!"
        );
    }

    #[test]
    fn message_text_is_never_blank() {
        assert_eq!(
            MessageText::parse(" \n "),
            Err(ParseMessageTextError::Empty)
        );
    }

    #[test]
    fn message_text_has_up_to_2000_characters() {
        assert!(MessageText::parse(&"é".repeat(2_000)).is_ok());
        assert_eq!(
            MessageText::parse(&"é".repeat(2_001)),
            Err(ParseMessageTextError::TooLong { max: 2_000 })
        );
    }
}
