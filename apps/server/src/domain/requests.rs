//! Content Requests: Users request Content that isn't in the Library, and follow it in My Requests
//! until it's ready.
//!
//! Requesting a Content makes the User a Request Subscriber of its Content Request, which the first
//! request creates, with a job that has the Sources download the Content: see `source_requests`.
//! Every 10 seconds, `refresh` completes the Content Requests whose Content has Media Files, and
//! saves what the Sources show of the others' downloads. A Content Request Status is worked out
//! when it's read, from what's saved. Only Movies can be requested, for now.

pub mod jobs;
mod source_requests;

use anyhow::Context;
use jiff::{SignedDuration, Timestamp, civil::Date, tz::TimeZone};
use serde::Serialize;
use sqlx_otel::QueryAnnotateExt;
use tracing::Level;
use utoipa::ToSchema;

use self::jobs::SubmitContentRequest;
pub use self::source_requests::DownloadStateKind;
use crate::{
    api_client::HttpClient,
    db::Pool,
    domain::{
        accounts::{preferences::Locale, users::UserId},
        contents::{ContentId, ContentType, ExternalContentId, Image},
        sources::servarr::DownloadState,
    },
    utils::encryption::EncryptionKey,
};

/// The time a new Content Request reads Searching, while no Source shows its download, before it
/// reads Not Found
const SEARCHING_FOR: SignedDuration = SignedDuration::from_mins(5);

/// What a Content's page offers a User: Play once it's in the Library, Request while they can
/// request it, or the Content Request Status of the one they follow.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Availability {
    /// It has Media Files
    InLibrary,
    /// Its Content Type can't be requested yet
    Unrequestable,
    /// The User can request it: Request Content, or Get Notified once somebody else did
    Requestable,
    /// The User is a Request Subscriber of its Content Request
    Requested { status: ContentRequestStatus },
}

/// How far a Content Request got, which its Request Subscribers see.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ContentRequestStatus {
    /// Requested less than 5 minutes ago, and no Source shows its download yet
    Searching,
    /// Requested over 5 minutes ago, and no Source shows its download. The Sources keep looking
    NotFound,
    /// No Source shows its download, and its Content comes out after today
    NotReleased {
        #[schema(value_type = String, format = Date)]
        release_date: Date,
    },
    /// A Source downloads it
    Downloading {
        /// How much is done, from 0 to 100
        percent: u8,
    },
    /// A Source downloaded its file, which WatchClub hasn't imported yet
    Importing,
    /// Its download is stuck, which the Instance Administrator has to look into
    Failed,
    /// Its Content has had Media Files
    Completed,
}

/// The Content Requests a User follows, in My Requests.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, ToSchema)]
pub struct MyRequests {
    /// The Completed ones: the Ready Unseen first, then the last completed first
    pub ready: Vec<ReadyRequest>,
    /// The others, the last followed first
    pub on_the_way: Vec<RequestOnTheWay>,
}

/// A Completed Content Request that a User follows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct ReadyRequest {
    pub content: RequestedContent,
    /// Whether it was completed since the User last opened My Requests
    pub is_ready_unseen: bool,
}

/// A Content Request that a User follows, which isn't Completed yet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct RequestOnTheWay {
    pub content: RequestedContent,
    pub status: ContentRequestStatus,
}

/// The Content of a Content Request, as My Requests shows it, with its texts in one Locale.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct RequestedContent {
    pub id: ContentId,
    #[serde(flatten)]
    pub external_content_id: ExternalContentId,
    pub title: String,
    #[schema(required = true)]
    pub poster: Option<Image>,
}

/// The reason a Content wasn't requested.
#[derive(Debug, thiserror::Error)]
pub enum RequestContentError {
    #[error("no such Content")]
    NotFound,
    /// It's in the Library, or its Content Type can't be requested yet
    #[error("the Content can't be requested")]
    NotRequestable,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// Returns what the Content's page offers the User, or None when there's no such Content.
#[tracing::instrument(skip_all, fields(content.id = %content_id))]
pub async fn availability(
    db: &Pool,
    user_id: UserId,
    content_id: ContentId,
) -> anyhow::Result<Option<Availability>> {
    let Some(facts) = ContentFacts::read(db, user_id, content_id).await? else {
        return Ok(None);
    };

    let availability = if facts.is_in_library {
        Availability::InLibrary
    } else if let Some(followed) = facts.followed_request {
        let furthest_downloads = source_requests::furthest_downloads(db, &[content_id]).await?;
        let status_facts = StatusFacts {
            requested_at: followed.requested_at,
            is_completed: followed.is_completed,
            release_date: facts.release_date,
            furthest_download: furthest_downloads.get(&content_id).copied(),
        };
        Availability::Requested {
            status: status_facts.status(Timestamp::now()),
        }
    } else if facts.can_be_requested() {
        Availability::Requestable
    } else {
        Availability::Unrequestable
    };
    Ok(Some(availability))
}

/// Makes the User a Request Subscriber of the Content's Content Request, after creating it, and
/// queuing the job that has the Sources download the Content, when there's none.
///
/// It does Request Content, or Get Notified when somebody else requested the Content already. Doing
/// it again changes nothing.
#[tracing::instrument(skip_all, fields(content.id = %content_id))]
pub async fn request_content(
    db: &Pool,
    user_id: UserId,
    content_id: ContentId,
) -> Result<(), RequestContentError> {
    let facts = ContentFacts::read(db, user_id, content_id)
        .await?
        .ok_or(RequestContentError::NotFound)?;
    if !facts.can_be_requested() {
        return Err(RequestContentError::NotRequestable);
    }

    // Of two Users who request a Content at once, the second waits for the first's Content Request
    // to commit, then finds it: only the first creates it and queues the job
    let mut transaction = db.begin().await.context("failed to start a transaction")?;
    let created = sqlx::query_scalar!(
        r#"
        INSERT INTO content_requests (content_id, requested_by_id)
        VALUES ($1, $2)
        ON CONFLICT (content_id) DO NOTHING
        RETURNING content_id
        "#,
        content_id as ContentId,
        user_id as UserId,
    )
    .with_operation("INSERT", "content_requests")
    .fetch_optional(&mut transaction)
    .await
    .context("failed to create a Content Request")?
    .is_some();

    // Locks the Content Request until this commits: completing it meanwhile either waits, then
    // makes this User's place Ready Unseen too, or finished first, which this reads
    let completed_at = sqlx::query_scalar!(
        "SELECT completed_at FROM content_requests WHERE content_id = $1 FOR UPDATE",
        content_id as ContentId,
    )
    .with_operation("SELECT", "content_requests")
    .fetch_one(&mut transaction)
    .await
    .context("failed to lock a Content Request")?;
    sqlx::query!(
        r#"
        INSERT INTO request_subscribers (content_id, user_id, is_ready_unseen)
        VALUES ($1, $2, $3)
        ON CONFLICT (content_id, user_id) DO NOTHING
        "#,
        content_id as ContentId,
        user_id as UserId,
        completed_at.is_some(),
    )
    .with_operation("INSERT", "request_subscribers")
    .execute(&mut transaction)
    .await
    .context("failed to add a Request Subscriber")?;

    if created {
        crate::jobs::enqueue(&mut transaction, SubmitContentRequest { content_id })
            .await
            .context("failed to queue the job that submits a Content Request")?;
    }
    transaction
        .commit()
        .await
        .context("failed to request a Content")?;

    tracing::event!(
        name: "requests.requested",
        Level::INFO,
        request.created = created,
        "requested a Content",
    );
    Ok(())
}

/// Ends the User's place among the Request Subscribers of the Content's Content Request. Does
/// nothing when they're not one.
#[tracing::instrument(skip_all, fields(content.id = %content_id))]
pub async fn stop_getting_notified(
    db: &Pool,
    user_id: UserId,
    content_id: ContentId,
) -> anyhow::Result<()> {
    sqlx::query!(
        "DELETE FROM request_subscribers WHERE content_id = $1 AND user_id = $2",
        content_id as ContentId,
        user_id as UserId,
    )
    .with_operation("DELETE", "request_subscribers")
    .execute(db)
    .await
    .context("failed to remove a Request Subscriber")?;
    Ok(())
}

/// Returns the Content Requests the User is a Request Subscriber of, with their Content's title and
/// poster in the Locale.
#[tracing::instrument(skip_all)]
pub async fn list_for_user(
    db: &Pool,
    user_id: UserId,
    locale: Locale,
) -> anyhow::Result<MyRequests> {
    // Only Completed Content Requests are Ready Unseen, so this order lists the Completed ones
    // first, as `MyRequests` sorts them, then the others, the last followed first
    let rows = sqlx::query!(
        r#"
        SELECT r.content_id, c.content_type, c.main_external_id, l.title, l.poster, c.release_date,
            r.inserted_at AS requested_at, r.completed_at, s.is_ready_unseen
        FROM request_subscribers s
        JOIN content_requests r ON r.content_id = s.content_id
        JOIN contents c ON c.id = s.content_id
        JOIN content_localizations l ON l.content_id = s.content_id AND l.locale = $2
        WHERE s.user_id = $1
        ORDER BY s.is_ready_unseen DESC, r.completed_at DESC NULLS LAST, s.inserted_at DESC,
            s.content_id
        "#,
        user_id as UserId,
        locale as Locale,
    )
    .with_operation("SELECT", "request_subscribers")
    .fetch_all(db)
    .await
    .context("failed to list a User's Content Requests")?;

    // Only the incomplete ones' status comes from their downloads
    let incomplete_ids: Vec<_> = rows
        .iter()
        .filter(|row| row.completed_at.is_none())
        .map(|row| row.content_id)
        .collect();
    let furthest_downloads = source_requests::furthest_downloads(db, &incomplete_ids).await?;
    let now = Timestamp::now();
    let mut my_requests = MyRequests::default();
    for row in rows {
        let external_content_id = ExternalContentId::parse(row.content_type, &row.main_external_id)
            .with_context(|| {
                format!(
                    "a saved Content has the invalid External ID {}",
                    row.main_external_id
                )
            })?;
        let content = RequestedContent {
            id: row.content_id,
            external_content_id,
            title: row.title,
            poster: row.poster.map(|poster| poster.0),
        };

        if row.completed_at.is_some() {
            my_requests.ready.push(ReadyRequest {
                content,
                is_ready_unseen: row.is_ready_unseen,
            });
        } else {
            let facts = StatusFacts {
                requested_at: row.requested_at.to_jiff(),
                is_completed: false,
                release_date: row.release_date.map(jiff_sqlx::Date::to_jiff),
                furthest_download: furthest_downloads.get(&row.content_id).copied(),
            };
            my_requests.on_the_way.push(RequestOnTheWay {
                content,
                status: facts.status(now),
            });
        }
    }
    Ok(my_requests)
}

/// Saves that the User saw their Completed Content Requests, which are no longer Ready Unseen.
#[tracing::instrument(skip_all)]
pub async fn mark_seen(db: &Pool, user_id: UserId) -> anyhow::Result<()> {
    sqlx::query!(
        r#"
        UPDATE request_subscribers
        SET is_ready_unseen = false
        WHERE user_id = $1 AND is_ready_unseen
        "#,
        user_id as UserId,
    )
    .with_operation("UPDATE", "request_subscribers")
    .execute(db)
    .await
    .context("failed to save that a User saw their Content Requests")?;
    Ok(())
}

/// Returns the number of the User's Ready Unseen Content Requests.
#[tracing::instrument(skip_all)]
pub async fn count_ready_unseen(db: &Pool, user_id: UserId) -> anyhow::Result<i64> {
    let count = sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "count!"
        FROM request_subscribers
        WHERE user_id = $1 AND is_ready_unseen
        "#,
        user_id as UserId,
    )
    .with_operation("SELECT", "request_subscribers")
    .fetch_one(db)
    .await
    .context("failed to count a User's Ready Unseen Content Requests")?;
    Ok(count)
}

/// Brings the Content Requests up to date: completes those whose Content has Media Files, then
/// saves what the Sources show of the others' downloads.
#[tracing::instrument(skip_all)]
pub async fn refresh(
    db: &Pool,
    encryption_key: &EncryptionKey,
    http_client: &HttpClient,
) -> anyhow::Result<()> {
    complete_fulfilled(db).await?;
    source_requests::refresh(db, encryption_key, http_client).await
}

/// Completes the Content Requests whose Content has Media Files, which become Ready Unseen for their
/// Request Subscribers.
async fn complete_fulfilled(db: &Pool) -> anyhow::Result<()> {
    let mut transaction = db.begin().await.context("failed to start a transaction")?;
    // Locks the Content Requests it completes, as a request for one of them does: see
    // `request_content`
    let completed = sqlx::query_scalar!(
        r#"
        UPDATE content_requests r
        SET completed_at = now()
        WHERE r.completed_at IS NULL
            AND EXISTS (
                SELECT FROM media m
                JOIN media_parts p ON p.media_id = m.id
                JOIN media_file_parts f ON f.media_part_id = p.id
                WHERE m.content_id = r.content_id
            )
        RETURNING r.content_id
        "#
    )
    .with_operation("UPDATE", "content_requests")
    .fetch_all(&mut transaction)
    .await
    .context("failed to complete the fulfilled Content Requests")?;
    if completed.is_empty() {
        return Ok(());
    }

    // A statement of its own, which sees the Request Subscribers that the requests it waited for
    // added
    sqlx::query!(
        r#"
        UPDATE request_subscribers
        SET is_ready_unseen = true
        WHERE content_id = ANY($1)
        "#,
        &completed as &[ContentId],
    )
    .with_operation("UPDATE", "request_subscribers")
    .execute(&mut transaction)
    .await
    .context("failed to make completed Content Requests Ready Unseen")?;
    transaction
        .commit()
        .await
        .context("failed to complete the fulfilled Content Requests")?;

    tracing::event!(
        name: "requests.completed",
        Level::INFO,
        request.completed = completed.len(),
        "completed Content Requests, which their Request Subscribers can now watch",
    );
    Ok(())
}

/// What a Content's page shows a User, and whether they can request it, depend on, as the database
/// has it.
#[derive(Clone, Copy, Debug)]
struct ContentFacts {
    content_type: ContentType,
    /// The day it comes out, when its Metadata Provider knows it
    release_date: Option<Date>,
    /// Whether it has Media Files
    is_in_library: bool,
    /// Its Content Request, when the User is one of its Request Subscribers
    followed_request: Option<FollowedRequest>,
}

/// A Content Request that a User follows, as `ContentFacts` reads it.
#[derive(Clone, Copy, Debug)]
struct FollowedRequest {
    requested_at: Timestamp,
    is_completed: bool,
}

impl ContentFacts {
    /// Returns what the database has of the Content for the User, or None when there's no such
    /// Content.
    async fn read(
        db: &Pool,
        user_id: UserId,
        content_id: ContentId,
    ) -> anyhow::Result<Option<Self>> {
        let row = sqlx::query!(
            r#"
            SELECT c.content_type, c.release_date, r.inserted_at AS "requested_at?",
                r.completed_at, s.user_id IS NOT NULL AS "is_subscriber!",
                EXISTS (
                    SELECT FROM media m
                    JOIN media_parts p ON p.media_id = m.id
                    JOIN media_file_parts f ON f.media_part_id = p.id
                    WHERE m.content_id = c.id
                ) AS "is_in_library!"
            FROM contents c
            LEFT JOIN content_requests r ON r.content_id = c.id
            LEFT JOIN request_subscribers s ON s.content_id = c.id AND s.user_id = $2
            WHERE c.id = $1
            "#,
            content_id as ContentId,
            user_id as UserId,
        )
        .with_operation("SELECT", "contents")
        .fetch_optional(db)
        .await
        .context("failed to read a Content and its Content Request")?;

        Ok(row.map(|row| {
            let followed_request =
                row.requested_at
                    .filter(|_| row.is_subscriber)
                    .map(|requested_at| FollowedRequest {
                        requested_at: requested_at.to_jiff(),
                        is_completed: row.completed_at.is_some(),
                    });
            Self {
                content_type: row.content_type,
                release_date: row.release_date.map(jiff_sqlx::Date::to_jiff),
                is_in_library: row.is_in_library,
                followed_request,
            }
        }))
    }

    /// Returns whether a User can request the Content: a Movie that isn't in the Library, for now.
    fn can_be_requested(&self) -> bool {
        self.content_type == ContentType::Movie && !self.is_in_library
    }
}

/// What a Content Request's status comes from, as the database has it.
#[derive(Clone, Copy, Debug)]
struct StatusFacts {
    requested_at: Timestamp,
    is_completed: bool,
    /// The day its Content comes out, when its Metadata Provider knows it
    release_date: Option<Date>,
    /// The Download State of its Source Request that got furthest, when a Source shows one
    furthest_download: Option<DownloadState>,
}

impl StatusFacts {
    /// Returns the Content Request Status at `now`: Completed, else from the download that got
    /// furthest, else Not Released before its Content's release date, else Searching for the first
    /// 5 minutes of the request, and Not Found after.
    fn status(&self, now: Timestamp) -> ContentRequestStatus {
        if self.is_completed {
            return ContentRequestStatus::Completed;
        }

        match self.furthest_download {
            Some(DownloadState::Downloaded) => return ContentRequestStatus::Importing,
            Some(DownloadState::Downloading { percent }) => {
                return ContentRequestStatus::Downloading { percent };
            }
            Some(DownloadState::NeedsAttention) => return ContentRequestStatus::Failed,
            None => {}
        }

        let today = now.to_zoned(TimeZone::UTC).date();
        if let Some(release_date) = self.release_date
            && release_date > today
        {
            return ContentRequestStatus::NotReleased { release_date };
        }

        if self.requested_at > now - SEARCHING_FOR {
            ContentRequestStatus::Searching
        } else {
            ContentRequestStatus::NotFound
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: &str = "2026-12-08T12:00:00Z";

    fn facts(requested_minutes_ago: i64) -> StatusFacts {
        StatusFacts {
            requested_at: NOW.parse::<Timestamp>().unwrap()
                - SignedDuration::from_mins(requested_minutes_ago),
            is_completed: false,
            release_date: None,
            furthest_download: None,
        }
    }

    fn status(facts: StatusFacts) -> ContentRequestStatus {
        facts.status(NOW.parse().unwrap())
    }

    #[test]
    fn a_new_request_is_searching_for_5_minutes_then_not_found() {
        assert_eq!(status(facts(4)), ContentRequestStatus::Searching);
        assert_eq!(status(facts(5)), ContentRequestStatus::NotFound);
    }

    #[test]
    fn a_request_is_not_released_before_its_release_date() {
        let release_date = "2026-12-09".parse().unwrap();
        let tomorrow = StatusFacts {
            release_date: Some(release_date),
            ..facts(60)
        };
        let today = StatusFacts {
            release_date: Some("2026-12-08".parse().unwrap()),
            ..facts(60)
        };

        assert_eq!(
            status(tomorrow),
            ContentRequestStatus::NotReleased { release_date }
        );
        assert_eq!(status(today), ContentRequestStatus::NotFound);
    }

    #[test]
    fn a_download_decides_the_status_even_before_the_release_date() {
        let downloading = StatusFacts {
            release_date: Some("2027-01-01".parse().unwrap()),
            furthest_download: Some(DownloadState::Downloading { percent: 52 }),
            ..facts(60)
        };
        let downloaded = StatusFacts {
            furthest_download: Some(DownloadState::Downloaded),
            ..facts(60)
        };
        let stuck = StatusFacts {
            furthest_download: Some(DownloadState::NeedsAttention),
            ..facts(1)
        };

        assert_eq!(
            status(downloading),
            ContentRequestStatus::Downloading { percent: 52 }
        );
        assert_eq!(status(downloaded), ContentRequestStatus::Importing);
        assert_eq!(status(stuck), ContentRequestStatus::Failed);
    }

    #[test]
    fn a_completed_request_stays_completed() {
        let completed = StatusFacts {
            is_completed: true,
            furthest_download: Some(DownloadState::NeedsAttention),
            ..facts(60)
        };

        assert_eq!(status(completed), ContentRequestStatus::Completed);
    }
}
