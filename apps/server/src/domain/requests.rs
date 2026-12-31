//! Content Requests: Users request Content that isn't in the Library, and follow it in My Requests
//! until it's ready.
//!
//! Requesting a Content makes the User a Request Subscriber of its Content Request, which the first
//! request creates, with a job that has the Sources download the Content: see `source_requests`.
//! Every 30 seconds, `sync_content_requests_with_sources` saves what the Sources show of the
//! downloads, brings in the files they have, and completes the Content Requests that a Source
//! downloaded, once their Content has Media Files. A Content Request Status, and whether a Content
//! Request is Unseen, are worked out when they're read, from what's saved. Radarr downloads
//! the Movies, Sonarr the TV Shows, Sportarr the Sports Events, and Chaptarr the Books.

pub mod jobs;
mod source_requests;

use std::collections::{HashMap, HashSet};

use anyhow::Context;
use jiff::{SignedDuration, Timestamp, civil::Date, tz::TimeZone};
use serde::Serialize;
use sqlx_otel::QueryAnnotateExt;
use tracing::Level;
use utoipa::ToSchema;

use self::jobs::SubmitContentRequest;
pub use self::source_requests::DownloadStateKind;
use crate::{
    AppContext,
    changes::{Audience, Change},
    db::Pool,
    domain::{
        accounts::{preferences::Locale, users::UserId},
        contents::{self, ContentId, ContentType, ExternalContentId, Image, PosterContent},
        sources::{
            SourceId,
            servarr::{self, DownloadState, ServarrItemId},
        },
    },
};

/// The time a new Content Request reads Searching, while no Source shows its download, before it
/// reads Not Found
const SEARCHING_FOR: SignedDuration = SignedDuration::from_mins(5);

/// What a Content's Play or Request button offers a User, on its page or on its poster: Play once
/// it's in the Library, Request while they can request it, or the Content Request Status of the
/// one they follow. It offers nothing when nobody can request the Content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Availability {
    /// It has Media Files
    InLibrary,
    /// The User can request it: Request Content, or Get Notified once somebody else did
    Requestable,
    /// The User is a Request Subscriber of its Content Request
    Requested { status: ContentRequestStatus },
    /// The User can neither request it nor Get Notified
    NotRequestable { reason: NotRequestableReason },
}

/// The reason nobody can request a Content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum NotRequestableReason {
    /// The Instance has no Source of the app that downloads its Content Type
    NoSource,
    /// It isn't Open Content, and the Instance only lets Users request that
    NotOpenContent,
}

/// The Contents that the Instance lets its Users request, which its host chooses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestableContents {
    All,
    OpenContentsOnly,
}

impl RequestableContents {
    /// Returns whether the Instance lets its Users request the Content.
    fn allows(self, id: &ExternalContentId) -> bool {
        match self {
            Self::All => true,
            Self::OpenContentsOnly => contents::is_open_content(id),
        }
    }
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
    /// A Source downloaded it, and WatchClub hasn't imported its files yet
    Importing,
    /// Its download is stuck, which the Instance Administrator has to look into
    Failed,
    /// A Source downloaded it, and its Content then had Media Files
    Completed,
}

/// The Content Requests a User follows, in My Requests.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MyRequests {
    /// The Completed ones: the Unseen first, then the last completed first
    pub ready: Vec<ReadyRequest>,
    /// The others: the Unseen first, then the last followed first
    pub on_the_way: Vec<RequestOnTheWay>,
}

/// A Completed Content Request that a User follows.
#[derive(Clone, Debug, PartialEq)]
pub struct ReadyRequest {
    pub content: PosterContent,
    /// Whether the User hasn't seen it in My Requests since they followed it, or since it completed
    pub is_unseen: bool,
}

/// A Completed Content Request that a User follows, with when it completed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct CompletedRequest {
    pub content: RequestedContent,
    #[schema(value_type = String, format = DateTime)]
    pub completed_at: Timestamp,
}

/// A Content Request that a User follows, which isn't Completed yet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct RequestOnTheWay {
    pub content: RequestedContent,
    pub status: ContentRequestStatus,
    /// Whether the User hasn't seen it in My Requests since they followed it
    pub is_unseen: bool,
    /// A TV Show's aired episodes, and those with Media Files. Null for other Content
    #[schema(required = true)]
    pub episodes: Option<EpisodeCounts>,
}

/// How many of a TV Show's episodes have aired, and how many of those have Media Files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct EpisodeCounts {
    pub aired: u32,
    /// The aired episodes with Media Files, which Users can watch
    pub ready: u32,
}

/// The Content of a Content Request, as the rows of My Requests and the cards of For You show it,
/// with its texts in one Locale.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct RequestedContent {
    pub id: ContentId,
    #[serde(flatten)]
    pub external_content_id: ExternalContentId,
    pub title: String,
    #[schema(required = true)]
    pub poster: Option<Image>,
}

/// The reason the Availability of some Contents wasn't read.
#[derive(Debug, thiserror::Error)]
pub enum AvailabilityError {
    #[error("no such Content")]
    UnknownContent,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// The reason a Content wasn't requested.
#[derive(Debug, thiserror::Error)]
pub enum RequestContentError {
    #[error("no such Content")]
    NotFound,
    /// It's in the Library, no Source can download it, or the Instance doesn't let Users request it
    #[error("the Content can't be requested")]
    NotRequestable,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

impl From<AvailabilityError> for RequestContentError {
    fn from(error: AvailabilityError) -> Self {
        match error {
            AvailabilityError::UnknownContent => Self::NotFound,
            AvailabilityError::Internal(error) => Self::Internal(error),
        }
    }
}

/// Returns what each Content's Play or Request button offers the User, by Content. The apps ask
/// about the Contents of a screen at once, so one call answers them all.
#[tracing::instrument(skip_all, fields(content.count = content_ids.len()))]
pub async fn availability_by_content(
    db: &Pool,
    requestable_contents: RequestableContents,
    user_id: UserId,
    content_ids: &[ContentId],
) -> Result<HashMap<ContentId, Availability>, AvailabilityError> {
    let contents = AvailabilityRow::read_by_content(db, user_id, content_ids).await?;
    // WatchClub never deletes a Content, so an ID it doesn't have comes from a bug in the app
    let asked_content_ids: HashSet<ContentId> = content_ids.iter().copied().collect();
    if contents.len() < asked_content_ids.len() {
        return Err(AvailabilityError::UnknownContent);
    }

    let downloading_content_ids: Vec<ContentId> = contents
        .iter()
        .filter(|(_, content)| matches!(content, AvailabilityRow::Followed { .. }))
        .map(|(content_id, _)| *content_id)
        .collect();
    let furthest_downloads =
        source_requests::furthest_downloads(db, &downloading_content_ids).await?;

    // Only a Content left to request, which the Instance allows, needs a Source to download it
    let does_any_need_source = contents.values().any(|content| {
        matches!(
            content,
            AvailabilityRow::LeftToRequest { external_content_id }
                if requestable_contents.allows(external_content_id)
        )
    });
    let downloadable_content_types = if does_any_need_source {
        servarr::downloadable_content_types(db).await?
    } else {
        HashSet::new()
    };

    let now = Timestamp::now();
    let availabilities = contents
        .into_iter()
        .map(|(content_id, content)| {
            let furthest_download = furthest_downloads.get(&content_id).copied();
            let availability = Availability::decide(
                now,
                content,
                furthest_download,
                requestable_contents,
                &downloadable_content_types,
            );
            (content_id, availability)
        })
        .collect();
    Ok(availabilities)
}

/// Makes the User a Request Subscriber of the Content's Content Request, after creating it, and
/// queuing the job that has the Sources download the Content, when there's none.
///
/// It does Request Content, or Get Notified when somebody else requested the Content already. Doing
/// it again changes nothing. It refuses the Contents whose button doesn't offer Request.
#[tracing::instrument(skip_all, fields(content.id = %content_id))]
pub async fn request_content(
    context: &AppContext,
    user_id: UserId,
    content_id: ContentId,
) -> Result<(), RequestContentError> {
    let db = &context.db;
    let availability =
        availability_by_content(db, context.requestable_contents, user_id, &[content_id])
            .await?
            .remove(&content_id)
            .with_context(|| format!("no Availability was read for the Content {content_id}"))?;
    match availability {
        Availability::Requestable => {}
        // The User is a Request Subscriber already
        Availability::Requested { .. } => return Ok(()),
        Availability::InLibrary | Availability::NotRequestable { .. } => {
            return Err(RequestContentError::NotRequestable);
        }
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

    // Unseen until the User opens My Requests
    sqlx::query!(
        r#"
        INSERT INTO request_subscribers (content_id, user_id)
        VALUES ($1, $2)
        ON CONFLICT (content_id, user_id) DO NOTHING
        "#,
        content_id as ContentId,
        user_id as UserId,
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

    // Only this User's Play or Request button changes: the others could already Get Notified
    context
        .changes
        .publish(Change::Availability { content_id }, Audience::User(user_id));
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
    context: &AppContext,
    user_id: UserId,
    content_id: ContentId,
) -> anyhow::Result<()> {
    sqlx::query!(
        "DELETE FROM request_subscribers WHERE content_id = $1 AND user_id = $2",
        content_id as ContentId,
        user_id as UserId,
    )
    .with_operation("DELETE", "request_subscribers")
    .execute(&context.db)
    .await
    .context("failed to remove a Request Subscriber")?;

    context
        .changes
        .publish(Change::Availability { content_id }, Audience::User(user_id));
    Ok(())
}

/// Returns the Content Requests the User is a Request Subscriber of, with their Content's texts in
/// the Locale, and a TV Show's episodes while it's on the way.
#[tracing::instrument(skip_all)]
pub async fn list_for_user(
    db: &Pool,
    user_id: UserId,
    locale: Locale,
) -> anyhow::Result<MyRequests> {
    let now = Timestamp::now();

    // The Completed ones first, then the others, each in the order `MyRequests` lists them. The
    // episodes of the TV Shows on the way that aired by today, with those that have Media Files
    let rows = sqlx::query!(
        r#"
        WITH episodes AS (
            SELECT m.content_id, count(*) AS aired,
                count(*) FILTER (
                    WHERE EXISTS (
                        SELECT FROM media_parts p
                        JOIN media_file_parts f ON f.media_part_id = p.id
                        WHERE p.media_id = m.id
                    )
                ) AS ready
            FROM request_subscribers s
            JOIN content_requests r ON r.content_id = s.content_id
            JOIN media m ON m.content_id = s.content_id
            JOIN media_releases mr ON mr.media_id = m.id
            WHERE s.user_id = $1
                AND r.completed_at IS NULL
                AND m.media_type = 'tv_show_episode'
                AND mr.is_released
            GROUP BY m.content_id
        )
        SELECT r.content_id, c.content_type, c.main_external_id, l.title, l.poster, c.release_date,
            c.rating, c.original_language, r.inserted_at AS requested_at, r.completed_at,
            unseen.is_unseen AS "is_unseen!", e.aired AS "aired_episode_count?",
            e.ready AS "ready_episode_count?"
        FROM request_subscribers s
        JOIN content_requests r ON r.content_id = s.content_id
        JOIN contents c ON c.id = s.content_id
        JOIN content_localizations l ON l.content_id = s.content_id AND l.locale = $2
        LEFT JOIN episodes e ON e.content_id = s.content_id
        CROSS JOIN LATERAL (
            SELECT s.last_seen_at IS NULL
                OR coalesce(r.completed_at > s.last_seen_at, false) AS is_unseen
        ) unseen
        WHERE s.user_id = $1
        ORDER BY r.completed_at IS NULL, unseen.is_unseen DESC, r.completed_at DESC,
            s.inserted_at DESC, s.content_id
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
    let mut my_requests = MyRequests::default();
    for row in rows {
        let external_content_id =
            ExternalContentId::from_saved(row.content_type, &row.main_external_id)?;
        let poster = row.poster.map(|poster| poster.0);
        let release_date = row.release_date.map(jiff_sqlx::Date::to_jiff);

        if row.completed_at.is_some() {
            my_requests.ready.push(ReadyRequest {
                content: PosterContent {
                    id: row.content_id,
                    external_content_id,
                    title: row.title,
                    poster,
                    release_date,
                    rating: row.rating,
                    original_language: row.original_language,
                },
                is_unseen: row.is_unseen,
            });
        } else {
            let followed_request = FollowedRequest {
                requested_at: row.requested_at.to_jiff(),
                is_completed: false,
            };
            let status = ContentRequestStatus::at(
                now,
                followed_request,
                release_date,
                furthest_downloads.get(&row.content_id).copied(),
            );

            let episodes = if row.content_type == ContentType::TvShow {
                Some(EpisodeCounts {
                    aired: episode_count(row.aired_episode_count)?,
                    ready: episode_count(row.ready_episode_count)?,
                })
            } else {
                None
            };
            my_requests.on_the_way.push(RequestOnTheWay {
                content: RequestedContent {
                    id: row.content_id,
                    external_content_id,
                    title: row.title,
                    poster,
                },
                status,
                is_unseen: row.is_unseen,
                episodes,
            });
        }
    }
    Ok(my_requests)
}

/// Returns the Content Requests the User follows that completed last, the newest first, with their
/// Content's title and poster in the Locale. Those whose Content left the Library don't count.
#[tracing::instrument(skip_all)]
pub async fn latest_completed_requests(
    db: &Pool,
    user_id: UserId,
    locale: Locale,
    limit: u32,
) -> anyhow::Result<Vec<CompletedRequest>> {
    let rows = sqlx::query!(
        r#"
        SELECT c.id, c.content_type, c.main_external_id, l.title, l.poster,
            r.completed_at AS "completed_at!"
        FROM request_subscribers s
        JOIN content_requests r ON r.content_id = s.content_id
        JOIN contents c ON c.id = s.content_id
        JOIN content_localizations l ON l.content_id = s.content_id AND l.locale = $2
        WHERE s.user_id = $1
            AND r.completed_at IS NOT NULL
            AND EXISTS (SELECT FROM media_in_library i WHERE i.content_id = s.content_id)
        ORDER BY r.completed_at DESC, s.content_id
        LIMIT $3
        "#,
        user_id as UserId,
        locale as Locale,
        i64::from(limit),
    )
    .with_operation("SELECT", "request_subscribers")
    .fetch_all(db)
    .await
    .context("failed to list a User's latest Completed Content Requests")?;

    rows.into_iter()
        .map(|row| {
            Ok(CompletedRequest {
                content: RequestedContent {
                    id: row.id,
                    external_content_id: ExternalContentId::from_saved(
                        row.content_type,
                        &row.main_external_id,
                    )?,
                    title: row.title,
                    poster: row.poster.map(|poster| poster.0),
                },
                completed_at: row.completed_at.to_jiff(),
            })
        })
        .collect()
}

/// Returns a number of episodes that the database counted, or 0 when it counted none.
fn episode_count(count: Option<i64>) -> anyhow::Result<u32> {
    u32::try_from(count.unwrap_or(0)).context("a TV Show has more episodes than WatchClub counts")
}

/// Saves that the User saw their Content Requests in My Requests, which are no longer Unseen.
#[tracing::instrument(skip_all)]
pub async fn mark_content_requests_seen(
    context: &AppContext,
    user_id: UserId,
) -> anyhow::Result<()> {
    sqlx::query!(
        r#"
        UPDATE request_subscribers s
        SET last_seen_at = now()
        FROM content_requests r
        WHERE s.user_id = $1
            AND r.content_id = s.content_id
            AND (s.last_seen_at IS NULL OR r.completed_at > s.last_seen_at)
        "#,
        user_id as UserId,
    )
    .with_operation("UPDATE", "request_subscribers")
    .execute(&context.db)
    .await
    .context("failed to save that a User saw their Content Requests")?;
    Ok(())
}

/// Returns the number of the User's Unseen Content Requests: those they followed, or that
/// completed, since they last opened My Requests.
#[tracing::instrument(skip_all)]
pub async fn count_unseen(db: &Pool, user_id: UserId) -> anyhow::Result<i64> {
    let count = sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "count!"
        FROM request_subscribers s
        JOIN content_requests r ON r.content_id = s.content_id
        WHERE s.user_id = $1 AND (s.last_seen_at IS NULL OR r.completed_at > s.last_seen_at)
        "#,
        user_id as UserId,
    )
    .with_operation("SELECT", "request_subscribers")
    .fetch_one(db)
    .await
    .context("failed to count a User's Unseen Content Requests")?;
    Ok(count)
}

/// Returns the Content of each of the Source's Source Requests, by the app's ID of it: the oldest
/// request's when two share one, such as two Books that Chaptarr merged into one.
#[tracing::instrument(skip_all, fields(source.id = %source_id))]
pub async fn requested_contents(
    db: &Pool,
    source_id: SourceId,
) -> anyhow::Result<HashMap<ServarrItemId, ExternalContentId>> {
    let rows = sqlx::query!(
        r#"
        SELECT DISTINCT ON (s.item_id) s.item_id, c.content_type, c.main_external_id
        FROM source_requests s
        JOIN contents c ON c.id = s.content_id
        WHERE s.source_id = $1
        ORDER BY s.item_id, s.inserted_at, s.content_id
        "#,
        source_id as SourceId,
    )
    .with_operation("SELECT", "source_requests")
    .fetch_all(db)
    .await
    .context("failed to list the Source's Source Requests")?;

    rows.into_iter()
        .map(|row| {
            let content = ExternalContentId::from_saved(row.content_type, &row.main_external_id)?;
            Ok((row.item_id, content))
        })
        .collect()
}

/// Brings the Content Requests up to date: saves what the Sources show of their downloads, brings
/// in the files they have, then completes the Content Requests that a Source downloaded, whose
/// Content has Media Files, which a file brought in completes at once.
#[tracing::instrument(skip_all)]
pub async fn sync_content_requests_with_sources(context: &AppContext) -> anyhow::Result<()> {
    source_requests::follow_downloads(context).await?;
    complete_downloaded_requests(context).await
}

/// Completes the Content Requests that a Source shows Downloaded, whose Content has Media Files,
/// which become Unseen for their Request Subscribers once more. Content that came in another way,
/// such as from a folder, doesn't complete its Content Request.
async fn complete_downloaded_requests(context: &AppContext) -> anyhow::Result<()> {
    let completed_content_ids = sqlx::query_scalar!(
        r#"
        UPDATE content_requests r
        SET completed_at = now()
        WHERE r.completed_at IS NULL
            AND EXISTS (
                SELECT FROM source_requests s
                WHERE s.content_id = r.content_id AND s.download_state = 'downloaded'
            )
            AND EXISTS (SELECT FROM media_in_library i WHERE i.content_id = r.content_id)
        RETURNING r.content_id
        "#
    )
    .with_operation("UPDATE", "content_requests")
    .fetch_all(&context.db)
    .await
    .context("failed to complete the fulfilled Content Requests")?;

    publish_availability_changes(context, &completed_content_ids);
    if !completed_content_ids.is_empty() {
        tracing::event!(
            name: "requests.completed",
            Level::INFO,
            request.completed = completed_content_ids.len(),
            "completed Content Requests, which their Request Subscribers can now watch",
        );
    }
    Ok(())
}

/// Tells every app that these Contents' Play or Request button changed, such as when a download
/// moves on: whoever follows their Content Request sees its status.
pub(super) fn publish_availability_changes(context: &AppContext, content_ids: &[ContentId]) {
    for &content_id in content_ids {
        context
            .changes
            .publish(Change::Availability { content_id }, Audience::Everyone);
    }
}

/// What the database has of a Content for a User, which decides its Availability. The first variant
/// that fits it wins.
#[derive(Clone, Debug)]
enum AvailabilityRow {
    /// It has Media Files
    InLibrary,
    /// The User is a Request Subscriber of its Content Request, which shows its status even once
    /// nobody can request the Content
    Followed {
        request: FollowedRequest,
        /// The day it comes out, when its Metadata Provider knows it
        release_date: Option<Date>,
    },
    /// The User can request it, if the Instance lets them and a Source can download its type
    LeftToRequest {
        external_content_id: ExternalContentId,
    },
}

/// A Content Request that a User follows: what its status comes from.
#[derive(Clone, Copy, Debug)]
struct FollowedRequest {
    requested_at: Timestamp,
    is_completed: bool,
}

impl AvailabilityRow {
    /// Returns what the database has of each of the Contents for the User, by Content. It leaves
    /// out the IDs that aren't Contents.
    async fn read_by_content(
        db: &Pool,
        user_id: UserId,
        content_ids: &[ContentId],
    ) -> anyhow::Result<HashMap<ContentId, Self>> {
        let rows = sqlx::query!(
            r#"
            SELECT c.id AS "id!", c.content_type AS "content_type!",
                c.main_external_id AS "main_external_id!", c.release_date,
                r.inserted_at AS "requested_at?", r.completed_at,
                s.user_id IS NOT NULL AS "is_subscriber!",
                EXISTS (
                    SELECT FROM media_in_library i WHERE i.content_id = c.id
                ) AS "is_in_library!"
            FROM contents c
            LEFT JOIN content_requests r ON r.content_id = c.id
            LEFT JOIN request_subscribers s ON s.content_id = c.id AND s.user_id = $2
            WHERE c.id = ANY($1)
            "#,
            content_ids as &[ContentId],
            user_id as UserId,
        )
        .with_operation("SELECT", "contents")
        .fetch_all(db)
        .await
        .context("failed to read Contents and their Content Requests")?;

        let contents = rows.into_iter().map(|row| {
            let followed_since = row.requested_at.filter(|_| row.is_subscriber);
            let content = if row.is_in_library {
                Self::InLibrary
            } else if let Some(requested_at) = followed_since {
                Self::Followed {
                    request: FollowedRequest {
                        requested_at: requested_at.to_jiff(),
                        is_completed: row.completed_at.is_some(),
                    },
                    release_date: row.release_date.map(jiff_sqlx::Date::to_jiff),
                }
            } else {
                Self::LeftToRequest {
                    external_content_id: ExternalContentId::from_saved(
                        row.content_type,
                        &row.main_external_id,
                    )?,
                }
            };
            Ok((row.id, content))
        });
        contents.collect()
    }
}

impl Availability {
    /// Returns what the Content's Play or Request button offers the User at `now`, where
    /// `furthest_download` is how far the download of its Content Request got,
    /// `requestable_contents` what the Instance lets Users request, and
    /// `downloadable_content_types` the types that a Source can download.
    fn decide(
        now: Timestamp,
        content: AvailabilityRow,
        furthest_download: Option<DownloadState>,
        requestable_contents: RequestableContents,
        downloadable_content_types: &HashSet<ContentType>,
    ) -> Self {
        match content {
            AvailabilityRow::InLibrary => Self::InLibrary,
            AvailabilityRow::Followed {
                request,
                release_date,
            } => Self::Requested {
                status: ContentRequestStatus::at(now, request, release_date, furthest_download),
            },
            AvailabilityRow::LeftToRequest {
                external_content_id,
            } => {
                // Before the Sources, as adding one wouldn't let Users request it
                if !requestable_contents.allows(&external_content_id) {
                    Self::NotRequestable {
                        reason: NotRequestableReason::NotOpenContent,
                    }
                } else if downloadable_content_types.contains(&external_content_id.content_type()) {
                    Self::Requestable
                } else {
                    Self::NotRequestable {
                        reason: NotRequestableReason::NoSource,
                    }
                }
            }
        }
    }
}

impl ContentRequestStatus {
    /// Returns how far the Content Request got at `now`: Completed, else from the download that
    /// got furthest, else Not Released before its Content's release date, else Searching for the
    /// first 5 minutes of the request, and Not Found after.
    ///
    /// `release_date` is its Content's, when its Metadata Provider knows it, and
    /// `furthest_download` the Download State of its Source Request that got furthest.
    fn at(
        now: Timestamp,
        request: FollowedRequest,
        release_date: Option<Date>,
        furthest_download: Option<DownloadState>,
    ) -> Self {
        if request.is_completed {
            return Self::Completed;
        }

        match furthest_download {
            Some(DownloadState::Downloaded) => return Self::Importing,
            Some(DownloadState::Downloading { percent }) => {
                return Self::Downloading { percent };
            }
            Some(DownloadState::NeedsAttention) => return Self::Failed,
            // No Source downloads it anymore
            Some(DownloadState::Deleted) | None => {}
        }

        let today = now.to_zoned(TimeZone::UTC).date();
        if let Some(release_date) = release_date
            && release_date > today
        {
            return Self::NotReleased { release_date };
        }

        if request.requested_at > now - SEARCHING_FOR {
            Self::Searching
        } else {
            Self::NotFound
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: &str = "2026-12-08T12:00:00Z";

    /// Returns a Content Request that the User followed that many minutes before `NOW`, which no
    /// Source downloaded yet.
    fn request_made(requested_minutes_ago: i64) -> FollowedRequest {
        FollowedRequest {
            requested_at: NOW.parse::<Timestamp>().unwrap()
                - SignedDuration::from_mins(requested_minutes_ago),
            is_completed: false,
        }
    }

    /// Returns how far the Content Request got at `NOW`.
    fn status_now(
        request: FollowedRequest,
        release_date: Option<Date>,
        furthest_download: Option<DownloadState>,
    ) -> ContentRequestStatus {
        ContentRequestStatus::at(
            NOW.parse().unwrap(),
            request,
            release_date,
            furthest_download,
        )
    }

    #[test]
    fn a_new_request_is_searching_for_5_minutes_then_not_found() {
        assert_eq!(
            status_now(request_made(4), None, None),
            ContentRequestStatus::Searching
        );
        assert_eq!(
            status_now(request_made(5), None, None),
            ContentRequestStatus::NotFound
        );
    }

    #[test]
    fn a_request_is_not_released_before_its_release_date() {
        let tomorrow: Date = "2026-12-09".parse().unwrap();
        let today: Date = "2026-12-08".parse().unwrap();

        assert_eq!(
            status_now(request_made(60), Some(tomorrow), None),
            ContentRequestStatus::NotReleased {
                release_date: tomorrow
            }
        );
        assert_eq!(
            status_now(request_made(60), Some(today), None),
            ContentRequestStatus::NotFound
        );
    }

    #[test]
    fn a_download_decides_the_status_even_before_the_release_date() {
        let next_year: Date = "2027-01-01".parse().unwrap();

        assert_eq!(
            status_now(
                request_made(60),
                Some(next_year),
                Some(DownloadState::Downloading { percent: 52 })
            ),
            ContentRequestStatus::Downloading { percent: 52 }
        );
        assert_eq!(
            status_now(request_made(60), None, Some(DownloadState::Downloaded)),
            ContentRequestStatus::Importing
        );
        assert_eq!(
            status_now(request_made(1), None, Some(DownloadState::NeedsAttention)),
            ContentRequestStatus::Failed
        );
    }

    #[test]
    fn a_completed_request_stays_completed() {
        let completed = FollowedRequest {
            is_completed: true,
            ..request_made(60)
        };

        assert_eq!(
            status_now(completed, None, Some(DownloadState::NeedsAttention)),
            ContentRequestStatus::Completed
        );
    }
}
