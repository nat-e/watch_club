//! Browse: Users look through the Library's Content, one Content Type at a time, filtered and
//! sorted, a page after another.
//!
//! A page starts after the last Content of the page before it, whose place in the order the query
//! reads itself: the cursor is only that Content's ID. Each order sorts by a key that's never null,
//! as a missing date or Rating counts as the last, then by ID, so one comparison finds where the
//! next page starts, whatever the order.

use anyhow::Context;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use sqlx_otel::QueryAnnotateExt;
use utoipa::ToSchema;

use crate::{
    db::Pool,
    domain::{
        accounts::{preferences::Locale, users::UserId},
        contents::{ContentId, ContentType, ExternalContentId, Genre, Image},
    },
};

/// The most Contents a page holds
const PAGE_SIZE: usize = 40;

/// The orders Browse shows the Library in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LibrarySort {
    /// The latest to join the Library first
    #[default]
    RecentlyAdded,
    /// The highest Rating first, then those without one
    BestRated,
    /// The latest release date first, then those without one
    Newest,
    /// The earliest release date first, then those without one
    Oldest,
    /// The titles in the User's Locale, from A to Z, case and accents aside
    Title,
}

impl LibrarySort {
    /// Returns its name in the database query.
    const fn as_str(self) -> &'static str {
        match self {
            Self::RecentlyAdded => "recently_added",
            Self::BestRated => "best_rated",
            Self::Newest => "newest",
            Self::Oldest => "oldest",
            Self::Title => "title",
        }
    }
}

/// What Browse shows: the Library's Content of one Content Type that matches every filter, in one
/// order. An empty filter keeps everything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowseQuery {
    pub content_type: ContentType,
    /// Keeps the Content with any of these Genres
    pub genres: Vec<Genre>,
    /// Keeps the Content released in any of these decades, each its first year, such as 1990
    pub decades: Vec<i32>,
    /// Keeps the Content in any of these original languages, as ISO 639-1 codes such as `fr`
    pub original_languages: Vec<String>,
    /// Keeps the Content rated at least this, out of 10
    pub min_rating: Option<u8>,
    /// Keeps the Content this User hasn't Watched, what they're in the middle of included
    pub not_watched_by: Option<UserId>,
    /// Keeps the Content other Users recommended to this User
    pub recommended_to: Option<UserId>,
    pub sort: LibrarySort,
}

/// A Content in the Library, as its poster shows it in Browse and on Home, with its texts in one Locale.
#[derive(Clone, Debug, PartialEq, Serialize, ToSchema)]
pub struct LibraryContent {
    pub id: ContentId,
    #[serde(flatten)]
    pub external_content_id: ExternalContentId,
    pub title: String,
    #[schema(required = true)]
    pub poster: Option<Image>,
    /// The day it came out, first aired or takes place
    #[schema(value_type = Option<String>, format = Date, required = true)]
    pub release_date: Option<Date>,
    /// The average of its votes out of 10, to one decimal, or null when too few people voted
    #[schema(required = true)]
    pub rating: Option<f32>,
    /// Its original language, as an ISO 639-1 code such as `fr`
    #[schema(required = true)]
    pub original_language: Option<String>,
}

/// A page of Browse: 40 Contents at most.
#[derive(Clone, Debug, PartialEq, Serialize, ToSchema)]
pub struct LibraryPage {
    pub contents: Vec<LibraryContent>,
    /// The `after` of the next page, which is this page's last Content, or null on the last page
    #[schema(required = true)]
    pub next_after: Option<ContentId>,
}

/// The choices of Browse's filters for one Content Type: those its Content in the Library has.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct FilterChoices {
    /// The most common first
    pub genres: Vec<Genre>,
    /// The newest first, each its first year, such as 1990
    pub decades: Vec<i32>,
    /// The most common first, as ISO 639-1 codes such as `fr`
    pub original_languages: Vec<String>,
}

/// Returns the page of the Library's Content that matches the query, after the Content `after` in
/// its order, or from the first one, with their texts in the Locale. A page after a Content that
/// doesn't exist is empty.
#[tracing::instrument(
    skip_all,
    fields(content.type = ?query.content_type, browse.sort = ?query.sort),
)]
pub async fn browse(
    db: &Pool,
    query: &BrowseQuery,
    after: Option<ContentId>,
    locale: Locale,
) -> anyhow::Result<LibraryPage> {
    let min_rating = query.min_rating.map(f32::from);
    // One more than a page, which tells whether there's a next page
    let limit = i64::try_from(PAGE_SIZE + 1).expect("a page's size fits in an i64");

    // Each order's key is a column of `library` and `after`, and its comparison finds the
    // Contents past `after`. Titles compare in Unicode's root collation, the same for every Locale:
    // it suits English and French, and sorts the Polish "Ł" with "L" rather than after it
    let rows = sqlx::query!(
        r#"
        WITH library AS (
            SELECT c.id, c.content_type, c.main_external_id, l.title COLLATE "und-x-icu" AS title,
                l.poster, c.release_date, c.rating, c.original_language, c.added_to_library_at,
                coalesce(c.rating, -1) AS rating_key,
                coalesce(c.release_date, '-infinity') AS newest_key,
                coalesce(c.release_date, 'infinity') AS oldest_key
            FROM contents c
            JOIN content_localizations l ON l.content_id = c.id AND l.locale = $2
            WHERE c.content_type = $1
                AND EXISTS (
                    SELECT FROM media_in_library i WHERE i.content_id = c.id
                )
                AND (cardinality($3::genre[]) = 0 OR c.genres && $3)
                AND (
                    cardinality($4::integer[]) = 0
                    OR extract(year FROM c.release_date)::integer / 10 * 10 = ANY($4)
                )
                AND (cardinality($5::text[]) = 0 OR c.original_language = ANY($5))
                AND ($6::real IS NULL OR c.rating >= $6)
                -- Without a User, no row matches, which keeps everything
                AND NOT EXISTS (
                    SELECT FROM watched_contents w WHERE w.user_id = $10 AND w.content_id = c.id
                )
                AND (
                    $11::uuid IS NULL
                    OR EXISTS (
                        SELECT FROM recommended_contents r
                        WHERE r.user_id = $11 AND r.content_id = c.id
                    )
                )
        ),
        after AS (
            SELECT c.id, l.title COLLATE "und-x-icu" AS title, c.added_to_library_at,
                coalesce(c.rating, -1) AS rating_key,
                coalesce(c.release_date, '-infinity') AS newest_key,
                coalesce(c.release_date, 'infinity') AS oldest_key
            FROM contents c
            JOIN content_localizations l ON l.content_id = c.id AND l.locale = $2
            WHERE c.id = $8
        )
        SELECT c.id AS "id!", c.content_type AS "content_type!",
            c.main_external_id AS "main_external_id!", c.title AS "title!", c.poster,
            c.release_date, c.rating, c.original_language
        FROM library c
        WHERE $8::uuid IS NULL OR CASE $7::text
            WHEN 'recently_added'
                THEN (c.added_to_library_at, c.id) < (SELECT added_to_library_at, id FROM after)
            WHEN 'best_rated' THEN (c.rating_key, c.id) < (SELECT rating_key, id FROM after)
            WHEN 'newest' THEN (c.newest_key, c.id) < (SELECT newest_key, id FROM after)
            WHEN 'oldest' THEN (c.oldest_key, c.id) > (SELECT oldest_key, id FROM after)
            WHEN 'title' THEN (c.title, c.id) > (SELECT title, id FROM after)
        END
        ORDER BY
            CASE WHEN $7 = 'recently_added' THEN c.added_to_library_at END DESC,
            CASE WHEN $7 = 'best_rated' THEN c.rating_key END DESC,
            CASE WHEN $7 = 'newest' THEN c.newest_key END DESC,
            CASE WHEN $7 = 'oldest' THEN c.oldest_key END,
            CASE WHEN $7 = 'title' THEN c.title END,
            CASE WHEN $7 IN ('oldest', 'title') THEN c.id END,
            c.id DESC
        LIMIT $9
        "#,
        query.content_type as ContentType,
        locale as Locale,
        &query.genres as &[Genre],
        &query.decades,
        &query.original_languages,
        min_rating,
        query.sort.as_str(),
        after as Option<ContentId>,
        limit,
        query.not_watched_by as Option<UserId>,
        query.recommended_to as Option<UserId>,
    )
    .with_operation("SELECT", "contents")
    .fetch_all(db)
    .await
    .context("failed to read a page of the Library")?;

    let has_next_page = rows.len() > PAGE_SIZE;
    let contents = rows
        .into_iter()
        .take(PAGE_SIZE)
        .map(|row| {
            Ok(LibraryContent {
                id: row.id,
                external_content_id: ExternalContentId::from_saved(
                    row.content_type,
                    &row.main_external_id,
                )?,
                title: row.title,
                poster: row.poster.map(|poster| poster.0),
                release_date: row.release_date.map(jiff_sqlx::Date::to_jiff),
                rating: row.rating,
                original_language: row.original_language,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;

    let next_after = if has_next_page {
        contents.last().map(|content| content.id)
    } else {
        None
    };
    Ok(LibraryPage {
        contents,
        next_after,
    })
}

/// Returns the genres, decades and original languages of the Library's Content of the Content
/// Type, which Browse offers to filter it by.
#[tracing::instrument(skip_all, fields(content.type = ?content_type))]
pub async fn filter_choices(db: &Pool, content_type: ContentType) -> anyhow::Result<FilterChoices> {
    let choices = sqlx::query!(
        r#"
        WITH library AS (
            SELECT c.genres, c.release_date, c.original_language
            FROM contents c
            WHERE c.content_type = $1
                AND EXISTS (
                    SELECT FROM media_in_library i WHERE i.content_id = c.id
                )
        )
        SELECT
            ARRAY(
                SELECT genre
                FROM library, unnest(library.genres) AS genre
                GROUP BY genre
                ORDER BY count(*) DESC, genre
            ) AS "genres!: Vec<Genre>",
            ARRAY(
                SELECT DISTINCT extract(year FROM release_date)::integer / 10 * 10 AS decade
                FROM library
                WHERE release_date IS NOT NULL
                ORDER BY decade DESC
            ) AS "decades!",
            ARRAY(
                SELECT original_language
                FROM library
                WHERE original_language IS NOT NULL
                GROUP BY original_language
                ORDER BY count(*) DESC, original_language
            ) AS "original_languages!"
        "#,
        content_type as ContentType,
    )
    .with_operation("SELECT", "contents")
    .fetch_one(db)
    .await
    .context("failed to read the choices of Browse's filters")?;

    Ok(FilterChoices {
        genres: choices.genres,
        decades: choices.decades,
        original_languages: choices.original_languages,
    })
}
