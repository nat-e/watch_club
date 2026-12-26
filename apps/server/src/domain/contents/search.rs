//! The searches for Content: at the Metadata Providers, or only in the Library.

use std::num::NonZeroU32;

use anyhow::Context;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use sqlx::types::Json;
use sqlx_otel::QueryAnnotateExt;
use utoipa::ToSchema;

use super::{ContentType, ExternalContentId, Image, metadata::MetadataProviders};
use crate::{db::Pool, domain::accounts::preferences::Locale};

/// The most results a page of a search in the Library holds
const SEARCH_PAGE_SIZE: usize = 20;

/// The Content Types a search looks for, each at the Metadata Provider of its types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SearchScope {
    /// Movies and TV Shows, at TMDB
    MoviesAndTvShows,
    /// Sports Events, at sportarr.net
    SportsEvents,
    /// Books, at Hardcover
    Books,
}

impl SearchScope {
    /// Returns the types of the Content it finds.
    const fn content_types(self) -> &'static [ContentType] {
        match self {
            Self::MoviesAndTvShows => &[ContentType::Movie, ContentType::TvShow],
            Self::SportsEvents => &[ContentType::SportsEvent],
            Self::Books => &[ContentType::Book],
        }
    }
}

/// A Content that matches a search, with its texts in the User's language when its Metadata
/// Provider has them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct SearchResult {
    #[serde(flatten)]
    pub external_content_id: ExternalContentId,
    pub title: String,
    /// The day it came out, first aired or takes place, when its Metadata Provider knows it
    #[schema(value_type = Option<String>, format = Date, required = true)]
    pub date: Option<Date>,
    #[schema(required = true)]
    pub overview: Option<String>,
    #[schema(required = true)]
    pub poster: Option<Image>,
    /// The people or organizations that make it, the most important first, such as a Book's authors
    /// or a Sports Event's league, when its Metadata Provider says
    pub creators: Vec<String>,
}

/// A page of a search's results.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, ToSchema)]
pub struct SearchResults {
    /// The results, the closest first: in their Metadata Provider's order, or by the length of their
    /// title in the Library. Pages before the last can have none
    pub results: Vec<SearchResult>,
    /// The number of the next page, or null on the last one
    #[schema(value_type = Option<u32>, required = true, minimum = 2)]
    pub next_page: Option<NonZeroU32>,
}

/// Returns a page of the Content of the scope that matches the query, in their Metadata Provider's
/// order, with their texts in the Locale's language when it has them. A blank query matches nothing.
#[tracing::instrument(skip_all, fields(search.scope = ?scope, search.page = page))]
pub async fn search(
    metadata_providers: &MetadataProviders,
    query: &str,
    scope: SearchScope,
    page: NonZeroU32,
    locale: Locale,
) -> anyhow::Result<SearchResults> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(SearchResults::default());
    }

    match scope {
        SearchScope::MoviesAndTvShows => metadata_providers.tmdb.search(query, page, locale).await,
        SearchScope::SportsEvents => metadata_providers.sportarr.search(query, page).await,
        SearchScope::Books => metadata_providers.hardcover.search(query, page).await,
    }
}

/// Returns a page of the Library's Content of the scope whose titles match the query, the closest
/// first, with their texts in the Locale. A query without words matches nothing.
///
/// Each word of the query must start a word of one same title, in any order, whatever the case and
/// accents: the original title, or the one in any Locale. The closest title is the shortest.
#[tracing::instrument(skip_all, fields(search.scope = ?scope, search.page = page))]
pub async fn search_in_library(
    db: &Pool,
    query: &str,
    scope: SearchScope,
    page: NonZeroU32,
    locale: Locale,
) -> anyhow::Result<SearchResults> {
    let page_size = i64::try_from(SEARCH_PAGE_SIZE).expect("a page's size fits in an i64");
    let offset = i64::from(page.get() - 1) * page_size;
    // One more than a page, which tells whether there's a next page
    let limit = page_size + 1;

    // The query and the titles are normalized by the same expression, so that they compare: words in
    // lowercase, without accents, with a space in place of what separates them. Its collation knows
    // the letters of every alphabet, unlike the database's own when its locale is C.
    //
    // The words come from `unnest`: Postgres expects 1,000 of them from `string_to_table`, and in a large
    // Library it then spends longer compiling the query than running it
    let rows = sqlx::query!(
        r#"
        WITH query_word AS (
            SELECT word
            FROM unnest(string_to_array(
                regexp_replace(
                    lower(unaccent($1) COLLATE "und-x-icu"), '[^[:alnum:]]+', ' ', 'g'
                ),
                ' '
            )) AS word
            WHERE word <> ''
        ),
        library_title AS (
            SELECT c.id AS content_id,
                regexp_replace(
                    lower(unaccent(t.title) COLLATE "und-x-icu"), '[^[:alnum:]]+', ' ', 'g'
                ) AS title
            FROM contents c
            CROSS JOIN LATERAL (
                SELECT c.original_title AS title
                UNION
                SELECT l.title FROM content_localizations l WHERE l.content_id = c.id
            ) t
            WHERE c.content_type = ANY($2)
                AND EXISTS (
                    SELECT FROM media_in_library i WHERE i.content_id = c.id
                )
        ),
        -- Cut to the page here, so that only its Contents are read below
        found AS (
            SELECT t.content_id, min(length(t.title)) AS title_length
            FROM library_title t
            WHERE EXISTS (SELECT FROM query_word)
                AND NOT EXISTS (
                    SELECT FROM query_word q WHERE strpos(' ' || t.title, ' ' || q.word) = 0
                )
            GROUP BY t.content_id
            ORDER BY title_length, t.content_id
            LIMIT $4 OFFSET $5
        )
        SELECT c.content_type, c.main_external_id, l.title, c.release_date, l.poster,
            -- As at sportarr.net, whose search has no overviews
            CASE WHEN c.content_type <> 'sports_event' THEN l.overview END AS overview,
            ARRAY(
                SELECT credit.name
                FROM content_credits credit
                WHERE credit.content_id = c.id
                    AND credit.kind IN ('author', 'illustrator', 'league')
                GROUP BY credit.name
                ORDER BY min(credit.position)
            ) AS "creators!"
        FROM found
        JOIN contents c ON c.id = found.content_id
        JOIN content_localizations l ON l.content_id = c.id AND l.locale = $3
        ORDER BY found.title_length, c.id
        "#,
        query,
        scope.content_types() as &[ContentType],
        locale as Locale,
        limit,
        offset,
    )
    .with_operation("SELECT", "contents")
    .fetch_all(db)
    .await
    .context("failed to search the Library")?;

    let has_next_page = rows.len() > SEARCH_PAGE_SIZE;
    let results = rows
        .into_iter()
        .take(SEARCH_PAGE_SIZE)
        .map(|row| {
            Ok(SearchResult {
                external_content_id: ExternalContentId::from_saved(
                    row.content_type,
                    &row.main_external_id,
                )?,
                title: row.title,
                date: row.release_date.map(jiff_sqlx::Date::to_jiff),
                overview: row.overview,
                poster: row.poster.map(|Json(poster)| poster),
                creators: row.creators,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;

    let next_page = if has_next_page {
        page.checked_add(1)
    } else {
        None
    };
    Ok(SearchResults { results, next_page })
}
