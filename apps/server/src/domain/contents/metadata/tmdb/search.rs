//! TMDB's search for Movies and TV Shows, which Users do, and the searches that find the Movie or
//! the TV Show a file holds, from its IDs in other catalogs or its title and year.

use std::num::NonZeroU32;

use anyhow::Context;
use jiff::civil::Date;
use serde::Deserialize;

use super::{Tmdb, TmdbId, optional_date, optional_text, poster};
use crate::domain::{
    accounts::preferences::Locale,
    contents::{ExternalContentId, SearchResult, SearchResults},
};

/// The last page of results TMDB serves, whatever their number
const LAST_PAGE: u32 = 500;

/// The number of TMDB's pages a search reads at most to find some Content, as some only have people
const MAX_PAGES_READ: u32 = 5;

impl Tmdb {
    /// Returns a page of the Movies and TV Shows whose title matches the query, most relevant
    /// first, with their texts in the Locale's language. It leaves out adult content, and the
    /// videos: what TMDB lists as movies but flags as not truly ones, such as filmed sports events,
    /// concerts and compilations.
    ///
    /// TMDB's pages also list people, who aren't Content: when one has only people and videos, the
    /// search reads the next one, up to `MAX_PAGES_READ`, so that the apps don't load pages that
    /// show nothing.
    pub async fn search(
        &self,
        query: &str,
        mut page: NonZeroU32,
        locale: Locale,
    ) -> anyhow::Result<SearchResults> {
        let mut pages_read = 1;
        loop {
            let page_number = page.to_string();
            let params = [
                ("query", query),
                ("page", &page_number),
                ("include_adult", "false"),
                ("language", locale.language_tag()),
            ];
            let found: MultiSearchPage = self
                .api
                .get_required("/search/multi", &[], &params)
                .await
                .context("failed to search TMDB")?;

            let next_page = found.next_page();
            let results: Vec<_> = found
                .results
                .into_iter()
                .filter_map(search_result)
                .collect();

            match next_page {
                Some(next_page) if results.is_empty() && pages_read < MAX_PAGES_READ => {
                    page = next_page;
                    pages_read += 1;
                }
                _ => return Ok(SearchResults { results, next_page }),
            }
        }
    }

    /// Returns the TMDB ID of the Movie with this IMDb ID, or None when TMDB has none.
    pub async fn find_movie_by_imdb_id(&self, imdb_id: &str) -> anyhow::Result<Option<TmdbId>> {
        let found = self
            .find_by_external_id(imdb_id, "imdb_id")
            .await
            .context("failed to find a Movie at TMDB by its IMDb ID")?;
        Ok(found.movie_results.first().map(|movie| TmdbId(movie.id)))
    }

    /// Returns the TMDB ID of the Movie that best matches the title, out that year when there is
    /// one, or None when none matches.
    pub async fn find_movie_by_title(
        &self,
        title: &str,
        year: Option<i16>,
    ) -> anyhow::Result<Option<TmdbId>> {
        self.find_by_title("/search/movie", "primary_release_year", title, year)
            .await
            .context("failed to search TMDB for a Movie by its title")
    }

    /// Returns the TMDB ID of the TV Show with this TVDB ID, or None when TMDB has none.
    pub async fn find_tv_show_by_tvdb_id(&self, tvdb_id: u32) -> anyhow::Result<Option<TmdbId>> {
        let found = self
            .find_by_external_id(&tvdb_id.to_string(), "tvdb_id")
            .await
            .context("failed to find a TV Show at TMDB by its TVDB ID")?;
        Ok(found.tv_results.first().map(|tv_show| TmdbId(tv_show.id)))
    }

    /// Returns the TMDB ID of the TV Show with this IMDb ID, or None when TMDB has none.
    pub async fn find_tv_show_by_imdb_id(&self, imdb_id: &str) -> anyhow::Result<Option<TmdbId>> {
        let found = self
            .find_by_external_id(imdb_id, "imdb_id")
            .await
            .context("failed to find a TV Show at TMDB by its IMDb ID")?;
        Ok(found.tv_results.first().map(|tv_show| TmdbId(tv_show.id)))
    }

    /// Returns the TMDB ID of the TV Show that best matches the title, first aired that year when
    /// there is one, or None when none matches.
    pub async fn find_tv_show_by_title(
        &self,
        title: &str,
        year: Option<i16>,
    ) -> anyhow::Result<Option<TmdbId>> {
        self.find_by_title("/search/tv", "first_air_date_year", title, year)
            .await
            .context("failed to search TMDB for a TV Show by its title")
    }

    /// Returns what TMDB knows with this ID from another catalog, which `source` names, such as
    /// `imdb_id`.
    async fn find_by_external_id(
        &self,
        external_id: &str,
        source: &str,
    ) -> Result<FoundByExternalId, reqwest::Error> {
        self.api
            .get_required(
                "/find/{external_id}",
                &[external_id],
                &[("external_source", source)],
            )
            .await
    }

    /// Returns the TMDB ID of the first result of the search at `path`, for Movies or TV Shows,
    /// of the title, out that year when there is one, which the search's `year_param` takes.
    async fn find_by_title(
        &self,
        path: &'static str,
        year_param: &str,
        title: &str,
        year: Option<i16>,
    ) -> Result<Option<TmdbId>, reqwest::Error> {
        let year = year.map(|year| year.to_string());
        let mut params = vec![("query", title), ("include_adult", "false")];
        if let Some(year) = &year {
            params.push((year_param, year));
        }

        let found: TitleSearchPage = self.api.get_required(path, &[], &params).await?;
        Ok(found.results.first().map(|result| TmdbId(result.id)))
    }
}

/// Returns the Content a result of a search for Movies, TV Shows and people is, or None for a
/// person or a video.
fn search_result(result: MultiSearchResult) -> Option<SearchResult> {
    match result {
        MultiSearchResult::Movie(movie) if movie.video => None,
        MultiSearchResult::Movie(movie) => Some(SearchResult {
            external_content_id: ExternalContentId::Movie(TmdbId(movie.id)),
            title: movie.title,
            date: movie.release_date,
            overview: movie.overview,
            poster: movie.poster_path.as_deref().and_then(poster),
            // TMDB's search doesn't say who makes them
            creators: Vec::new(),
        }),
        MultiSearchResult::TvShow(tv_show) => Some(SearchResult {
            external_content_id: ExternalContentId::TvShow(TmdbId(tv_show.id)),
            title: tv_show.name,
            date: tv_show.first_air_date,
            overview: tv_show.overview,
            poster: tv_show.poster_path.as_deref().and_then(poster),
            // TMDB's search doesn't say who makes them
            creators: Vec::new(),
        }),
        MultiSearchResult::Person => None,
    }
}

/// What TMDB knows with an ID from another catalog, from `GET /find/{external_id}`, most relevant
/// first.
#[derive(Debug, Deserialize)]
struct FoundByExternalId {
    #[serde(default)]
    movie_results: Vec<Found>,
    #[serde(default)]
    tv_results: Vec<Found>,
}

/// A page of the results of a search for Movies or for TV Shows, of which only their IDs matter.
#[derive(Debug, Deserialize)]
struct TitleSearchPage {
    results: Vec<Found>,
}

/// A Movie or a TV Show that TMDB found, of which only its ID matters.
#[derive(Debug, Deserialize)]
struct Found {
    id: u32,
}

/// A page of the results of a search for Movies, TV Shows and people.
#[derive(Debug, Deserialize)]
struct MultiSearchPage {
    /// The page's number, from 1
    page: u32,
    results: Vec<MultiSearchResult>,
    /// The number of pages, of which TMDB serves the first 500
    total_pages: u32,
}

impl MultiSearchPage {
    /// Returns the number of the next page TMDB serves, or None on the last one.
    fn next_page(&self) -> Option<NonZeroU32> {
        NonZeroU32::new(self.page)
            .and_then(|page| page.checked_add(1))
            .filter(|next| next.get() <= self.total_pages.min(LAST_PAGE))
    }
}

/// A result of a search for Movies, TV Shows and people.
#[derive(Debug, Deserialize)]
#[serde(tag = "media_type", rename_all = "lowercase")]
enum MultiSearchResult {
    Movie(MovieResult),
    #[serde(rename = "tv")]
    TvShow(TvShowResult),
    Person,
}

/// A Movie in search results, with its texts in the search's language.
#[derive(Debug, Deserialize)]
struct MovieResult {
    id: u32,
    title: String,
    #[serde(default, deserialize_with = "optional_text")]
    overview: Option<String>,
    poster_path: Option<String>,
    #[serde(default, deserialize_with = "optional_date")]
    release_date: Option<Date>,
    /// Whether TMDB flags it as a video rather than a movie, such as a filmed sports event, a
    /// concert or a compilation
    #[serde(default)]
    video: bool,
}

/// A TV Show in search results, with its texts in the search's language.
#[derive(Debug, Deserialize)]
struct TvShowResult {
    id: u32,
    name: String,
    #[serde(default, deserialize_with = "optional_text")]
    overview: Option<String>,
    poster_path: Option<String>,
    #[serde(default, deserialize_with = "optional_date")]
    first_air_date: Option<Date>,
}
