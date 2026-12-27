//! The Activity Feed: what the Users finished playing lately, which every User sees on Home.
//!
//! `watch_progress` says when a User finishes a Media, which `add_finished_media` saves as a Feed
//! Event. The events of an evening share a Feed Entry, so that a binge makes one line. `list` reads
//! the entries by page, the latest first.

use std::{
    fmt::{self, Display, Formatter},
    str::FromStr,
};

use anyhow::Context;
use base64::{Engine, display::Base64Display, engine::general_purpose::URL_SAFE_NO_PAD};
use jiff::Timestamp;
use jiff_sqlx::ToSqlx as _;
use serde::{Deserialize, Serialize};
use sqlx::types::Json;
use sqlx_otel::QueryAnnotateExt;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    db::{Pool, Transaction},
    domain::{
        accounts::{
            preferences::Locale,
            users::{UserId, UserSummary},
        },
        contents::{ContentId, ContentType, ExternalContentId, Image, MediaId, MediaNumbers},
    },
};

/// How long after it started an entry takes in what its User finishes
const MAX_HOURS_TO_JOIN_ENTRY: i32 = 12;

/// The number of entries of a page
const PAGE_SIZE: usize = 8;

/// The most Contents an entry comes with. The apps count the others
const MAX_CONTENTS_PER_ENTRY: i64 = 4;

/// The unique ID of a Feed Entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(transparent)]
pub struct FeedEntryId(Uuid);

/// What one User finished within 12 hours, with its texts in one Locale.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct FeedEntry {
    pub id: FeedEntryId,
    pub user: UserSummary,
    /// When they finished the last of it
    #[schema(value_type = String, format = DateTime)]
    pub latest_at: Timestamp,
    /// The Contents they finished something of, the last finished first: 4 at most
    pub contents: Vec<FeedContent>,
    /// How many Contents the entry has in all
    pub content_count: u32,
}

/// A Content in a Feed Entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct FeedContent {
    pub id: ContentId,
    #[serde(flatten)]
    pub external_content_id: ExternalContentId,
    pub title: String,
    #[schema(required = true)]
    pub poster: Option<Image>,
    /// The Media the User finished, in watching order
    pub media: Vec<MediaNumbers>,
}

/// A page of the Activity Feed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct FeedPage {
    pub entries: Vec<FeedEntry>,
    /// Where the next page starts, or null on the last one
    #[schema(value_type = Option<String>, required = true)]
    pub next_after: Option<FeedCursor>,
}

/// The place of an entry in the feed, which the next page starts after. It holds the place itself
/// rather than name the entry, which can move up or go away before the next page loads.
///
/// The apps get it as opaque text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct FeedCursor {
    latest_at: Timestamp,
    entry_id: FeedEntryId,
}

/// The reason a text isn't a cursor.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("not a cursor of the Activity Feed")]
pub struct ParseFeedCursorError;

impl Display for FeedCursor {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        let place = format!("{}/{}", self.latest_at, self.entry_id.0);
        Base64Display::new(place.as_bytes(), &URL_SAFE_NO_PAD).fmt(formatter)
    }
}

impl FromStr for FeedCursor {
    type Err = ParseFeedCursorError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let bytes = URL_SAFE_NO_PAD
            .decode(text)
            .map_err(|_| ParseFeedCursorError)?;
        let place = String::from_utf8(bytes).map_err(|_| ParseFeedCursorError)?;
        let (latest_at, entry_id) = place.split_once('/').ok_or(ParseFeedCursorError)?;
        let latest_at: Timestamp = latest_at.parse().map_err(|_| ParseFeedCursorError)?;
        let entry_id = entry_id.parse().map_err(|_| ParseFeedCursorError)?;

        // Postgres refuses the first years that a Timestamp can hold
        if latest_at < Timestamp::UNIX_EPOCH {
            return Err(ParseFeedCursorError);
        }
        Ok(Self {
            latest_at,
            entry_id: FeedEntryId(entry_id),
        })
    }
}

impl TryFrom<String> for FeedCursor {
    type Error = ParseFeedCursorError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<FeedCursor> for String {
    fn from(cursor: FeedCursor) -> Self {
        cursor.to_string()
    }
}

/// Returns the page of the feed after `after`, or the first, with its texts in the Locale.
#[tracing::instrument(skip_all)]
pub async fn list(
    db: &Pool,
    after: Option<FeedCursor>,
    locale: Locale,
) -> anyhow::Result<FeedPage> {
    let rows = sqlx::query!(
        r#"
        WITH page AS (
            SELECT e.id, e.user_id, e.latest_at
            FROM feed_entries e
            -- Infinity, after every entry, rather than an OR, so the index ranges on both columns
            WHERE (e.latest_at, e.id) < (coalesce($1::timestamptz, 'infinity'), $2::uuid)
                AND EXISTS (SELECT FROM feed_events v WHERE v.feed_entry_id = e.id)
            ORDER BY e.latest_at DESC, e.id DESC
            LIMIT $3
        )
        SELECT p.id, p.latest_at, u.id AS user_id, u.username, u.profile_picture_id,
            finished.content_count AS "content_count!",
            finished.contents AS "contents!: Json<Vec<FinishedContent>>"
        FROM page p
        JOIN users u ON u.id = p.user_id
        CROSS JOIN LATERAL (
            WITH by_content AS (
                SELECT m.content_id,
                    row_number() OVER (ORDER BY max(v.inserted_at) DESC, m.content_id DESC) AS place,
                    count(*) OVER () AS content_count,
                    json_agg(json_build_object(
                        'group_number', m.group_number, 'number_in_group', m.number_in_group
                    ) ORDER BY o.watching_order) AS media
                FROM feed_events v
                JOIN media m ON m.id = v.media_id
                JOIN media_in_watching_order o ON o.media_id = m.id
                WHERE v.feed_entry_id = p.id
                GROUP BY m.content_id
            )
            SELECT max(by_content.content_count) AS content_count,
                json_agg(json_build_object(
                    'id', c.id, 'content_type', c.content_type,
                    'main_external_id', c.main_external_id, 'title', l.title, 'poster', l.poster,
                    'media', by_content.media
                ) ORDER BY by_content.place) AS contents
            FROM by_content
            JOIN contents c ON c.id = by_content.content_id
            JOIN content_localizations l ON l.content_id = c.id AND l.locale = $5
            WHERE by_content.place <= $4
        ) finished
        ORDER BY p.latest_at DESC, p.id DESC
        "#,
        after.map(|cursor| cursor.latest_at.to_sqlx()) as _,
        after.map(|cursor| cursor.entry_id) as Option<FeedEntryId>,
        // One more, which tells whether a page follows
        i64::try_from(PAGE_SIZE + 1)?,
        MAX_CONTENTS_PER_ENTRY,
        locale as Locale,
    )
    .with_operation("SELECT", "feed_entries")
    .fetch_all(db)
    .await
    .context("failed to list the Activity Feed")?;

    let has_next_page = rows.len() > PAGE_SIZE;
    let entries = rows.into_iter().take(PAGE_SIZE).map(|row| {
        let contents = row.contents.0.into_iter().map(FeedContent::try_from);
        Ok(FeedEntry {
            id: row.id,
            user: UserSummary {
                id: row.user_id,
                username: row.username,
                profile_picture_id: row.profile_picture_id,
            },
            latest_at: row.latest_at.to_jiff(),
            contents: contents.collect::<anyhow::Result<_>>()?,
            content_count: u32::try_from(row.content_count)?,
        })
    });
    let entries: Vec<FeedEntry> = entries.collect::<anyhow::Result<_>>()?;

    let last_place = entries.last().map(|entry| FeedCursor {
        latest_at: entry.latest_at,
        entry_id: entry.id,
    });
    Ok(FeedPage {
        entries,
        next_after: last_place.filter(|_| has_next_page),
    })
}

/// Adds the Media the User just finished playing to their latest entry, or to a new one when that
/// one started 12 hours ago or more. An entry holds each Media once.
///
/// Returns whether the feed changed: publish `Change::ActivityFeed` once the transaction is
/// committed.
#[tracing::instrument(skip_all, fields(media.count = media_ids.len()))]
pub async fn add_finished_media(
    transaction: &mut Transaction,
    user_id: UserId,
    media_ids: &[MediaId],
) -> anyhow::Result<bool> {
    // Such as during the end credits
    if media_ids.is_empty() {
        return Ok(false);
    }

    sqlx::query_scalar!(
        r#"
        WITH latest_entry AS (
            SELECT id
            FROM feed_entries
            WHERE user_id = $1 AND started_at > now() - make_interval(hours => $3)
            ORDER BY started_at DESC
            LIMIT 1
        ),
        new_entry AS (
            INSERT INTO feed_entries (user_id)
            SELECT $1
            WHERE NOT EXISTS (SELECT FROM latest_entry)
            RETURNING id
        ),
        entry_to_join AS (
            SELECT id FROM latest_entry
            UNION ALL
            SELECT id FROM new_entry
        ),
        added AS (
            INSERT INTO feed_events (feed_entry_id, media_id)
            SELECT e.id, media_id
            FROM entry_to_join e
            CROSS JOIN unnest($2::uuid[]) AS media_id
            ON CONFLICT (feed_entry_id, media_id) DO NOTHING
            RETURNING feed_entry_id
        ),
        -- A new entry is already at this time
        moved_up AS (
            UPDATE feed_entries
            SET latest_at = greatest(latest_at, now())
            WHERE id IN (SELECT feed_entry_id FROM added)
        )
        SELECT EXISTS (SELECT FROM added) AS "has_added!"
        "#,
        user_id as UserId,
        media_ids as &[MediaId],
        MAX_HOURS_TO_JOIN_ENTRY,
    )
    .with_operation("INSERT", "feed_events")
    .fetch_one(&mut *transaction)
    .await
    .context("failed to add what a User finished to the Activity Feed")
}

/// A Content of an entry, as the query of `list` builds it.
#[derive(Debug, Deserialize)]
struct FinishedContent {
    id: ContentId,
    content_type: ContentType,
    main_external_id: String,
    title: String,
    poster: Option<Image>,
    media: Vec<MediaNumbers>,
}

impl TryFrom<FinishedContent> for FeedContent {
    type Error = anyhow::Error;

    fn try_from(content: FinishedContent) -> anyhow::Result<Self> {
        Ok(Self {
            id: content.id,
            external_content_id: ExternalContentId::from_saved(
                content.content_type,
                &content.main_external_id,
            )?,
            title: content.title,
            poster: content.poster,
            media: content.media,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode(place: &str) -> String {
        URL_SAFE_NO_PAD.encode(place)
    }

    #[test]
    fn a_cursor_reads_back_to_the_microsecond() {
        let cursor = FeedCursor {
            latest_at: "2026-12-26T20:15:30.123456Z".parse().unwrap(),
            entry_id: FeedEntryId(Uuid::from_u128(7)),
        };

        assert_eq!(cursor.to_string().parse(), Ok(cursor));
    }

    #[test]
    fn refuses_what_isnt_a_cursor() {
        let id = Uuid::from_u128(7);
        for text in [
            String::new(),
            "not a cursor".to_owned(),
            encode("2026-12-26T20:15:30Z"),
            encode(&format!("yesterday/{id}")),
            encode("2026-12-26T20:15:30Z/7"),
            encode(&format!("-009000-01-01T00:00:00Z/{id}")),
        ] {
            assert_eq!(
                text.parse::<FeedCursor>(),
                Err(ParseFeedCursorError),
                "{text}"
            );
        }
    }
}
