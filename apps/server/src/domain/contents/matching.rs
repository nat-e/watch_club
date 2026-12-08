//! Matching: finding the Content and Media a file holds, from what the file says of them, at the
//! Metadata Provider of its Content Type.
//!
//! Movies and TV Show Episodes, at TMDB, for now. A file says what it can of its Content: Radarr
//! and Sonarr give its IDs and title, and a file's path gives its title and year, and sometimes an
//! ID. Each step below runs when the file says what it needs and the step before found no Content,
//! as TMDB sometimes no longer knows an ID, such as a duplicate it deleted. Then `episodes` finds a
//! file's TV Show Episodes among its TV Show's.

mod episodes;

use jiff::{SignedDuration, civil::Date};

use super::{ContentId, ExternalContentId, MediaId, metadata::MetadataProviders, store};
use crate::{
    db::Pool,
    domain::{accounts::preferences::Locale, contents::metadata::TmdbId},
};

/// The time after which matching saves a Content again, so that the files of one Content, which
/// an import matches one after the other, fetch it once
const SAVE_AGAIN_AFTER: SignedDuration = SignedDuration::from_mins(15);

/// What a file says of the Media it holds, which finds them at the Metadata Provider of their
/// Content Type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MediaIdentity {
    Movie(MovieIdentity),
    TvShowEpisodes(TvShowEpisodesIdentity),
}

/// What a file says of the Movie it holds, which finds the Movie at TMDB.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MovieIdentity {
    pub tmdb_id: Option<TmdbId>,
    /// Such as `tt0133093`
    pub imdb_id: Option<String>,
    pub title: Option<String>,
    /// The year it came out
    pub year: Option<i16>,
}

/// What a file says of the TV Show Episodes it holds, which finds them at TMDB.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TvShowEpisodesIdentity {
    pub tv_show: TvShowIdentity,
    /// In watching order, none when the file's name gives no season and episode
    pub episodes: Vec<EpisodeIdentity>,
}

/// What a file says of the TV Show its TV Show Episodes are from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TvShowIdentity {
    pub tmdb_id: Option<TmdbId>,
    pub tvdb_id: Option<u32>,
    /// Such as `tt0052451`
    pub imdb_id: Option<String>,
    pub title: Option<String>,
    /// The year it first aired
    pub year: Option<i16>,
}

/// What a file says of one TV Show Episode it holds, numbered like TVDB, as Sonarr and most file
/// names do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EpisodeIdentity {
    pub season_number: i32,
    pub episode_number: i32,
    pub title: Option<String>,
    /// The day it aired, which Sonarr gives and file names don't
    pub air_date: Option<Date>,
}

/// A Part of a Media that a file holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MatchedPart {
    pub media_id: MediaId,
    /// From 1, in watching order
    pub number: i32,
}

/// Finds the Media that the identity describes at TMDB, and returns the Parts of them the file
/// holds, in watching order, or none when it's Unmatched.
#[tracing::instrument(skip_all)]
pub async fn match_media(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    identity: &MediaIdentity,
) -> anyhow::Result<Vec<MatchedPart>> {
    match identity {
        MediaIdentity::Movie(movie) => {
            let media_id = match_movie(db, metadata_providers, movie).await?;
            Ok(media_id
                .map(|media_id| MatchedPart {
                    media_id,
                    number: 1,
                })
                .into_iter()
                .collect())
        }
        MediaIdentity::TvShowEpisodes(episodes) => {
            match_tv_show_episodes(db, metadata_providers, episodes).await
        }
    }
}

/// Finds the Movie that the identity describes at TMDB, by its TMDB ID, else its IMDb ID, else its
/// title and year, saves it unless it was saved in the last 15 minutes, and returns its Media, or
/// None when no step finds it.
async fn match_movie(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    identity: &MovieIdentity,
) -> anyhow::Result<Option<MediaId>> {
    let Some(movie_id) = find_movie(db, metadata_providers, identity).await? else {
        return Ok(None);
    };

    // The Movie's one Media, which saving the Movie created
    store::find_movie_media_id(db, movie_id).await
}

/// Finds the Movie that the identity describes at TMDB, saves it unless it was saved in the last
/// 15 minutes, and returns its ID, or None when no step finds it.
async fn find_movie(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    identity: &MovieIdentity,
) -> anyhow::Result<Option<ContentId>> {
    let tmdb = &metadata_providers.tmdb;

    // 1. The TMDB ID the file names, which Radarr always gives
    if let Some(tmdb_id) = identity.tmdb_id
        && let Some(movie_id) = save_movie(db, metadata_providers, tmdb_id).await?
    {
        return Ok(Some(movie_id));
    }

    // 2. Else its IMDb ID, which TMDB says the Movie of
    if let Some(imdb_id) = &identity.imdb_id
        && let Some(tmdb_id) = tmdb.find_movie_by_imdb_id(imdb_id).await?
        && let Some(movie_id) = save_movie(db, metadata_providers, tmdb_id).await?
    {
        return Ok(Some(movie_id));
    }

    // 3. Else its title and year, which TMDB's search answers with its best match
    if let Some(title) = &identity.title
        && let Some(tmdb_id) = tmdb.find_movie_by_title(title, identity.year).await?
    {
        return save_movie(db, metadata_providers, tmdb_id).await;
    }

    Ok(None)
}

/// Finds the TV Show that the identity describes at TMDB, by its TMDB ID, else its TVDB ID, else
/// its IMDb ID, else its title and year, saves it unless it was saved in the last 15 minutes, and
/// returns the Parts of its TV Show Episodes the file holds, or none when it's Unmatched.
async fn match_tv_show_episodes(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    identity: &TvShowEpisodesIdentity,
) -> anyhow::Result<Vec<MatchedPart>> {
    // A file whose name gives no episode can't hold any: no need to look for its TV Show
    if identity.episodes.is_empty() {
        return Ok(Vec::new());
    }
    let Some(tv_show_id) = find_tv_show(db, metadata_providers, &identity.tv_show).await? else {
        return Ok(Vec::new());
    };

    // Sonarr's titles, and most file names', are in English
    let tv_show_episodes = store::list_media(db, tv_show_id, Locale::EnUs).await?;
    Ok(episodes::find_parts(&tv_show_episodes, &identity.episodes).unwrap_or_default())
}

/// Finds the TV Show that the identity describes at TMDB, saves it unless it was saved in the last
/// 15 minutes, and returns its ID, or None when no step finds it.
async fn find_tv_show(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    identity: &TvShowIdentity,
) -> anyhow::Result<Option<ContentId>> {
    let tmdb = &metadata_providers.tmdb;

    // 1. The TMDB ID the file names, which Sonarr gives for most series
    if let Some(tmdb_id) = identity.tmdb_id
        && let Some(tv_show_id) = save_tv_show(db, metadata_providers, tmdb_id).await?
    {
        return Ok(Some(tv_show_id));
    }

    // 2. Else its TVDB ID, which Sonarr always gives
    if let Some(tvdb_id) = identity.tvdb_id
        && let Some(tmdb_id) = tmdb.find_tv_show_by_tvdb_id(tvdb_id).await?
        && let Some(tv_show_id) = save_tv_show(db, metadata_providers, tmdb_id).await?
    {
        return Ok(Some(tv_show_id));
    }

    // 3. Else its IMDb ID
    if let Some(imdb_id) = &identity.imdb_id
        && let Some(tmdb_id) = tmdb.find_tv_show_by_imdb_id(imdb_id).await?
        && let Some(tv_show_id) = save_tv_show(db, metadata_providers, tmdb_id).await?
    {
        return Ok(Some(tv_show_id));
    }

    // 4. Else its title and year, which TMDB's search answers with its best match
    if let Some(title) = &identity.title
        && let Some(tmdb_id) = tmdb.find_tv_show_by_title(title, identity.year).await?
    {
        return save_tv_show(db, metadata_providers, tmdb_id).await;
    }

    Ok(None)
}

/// Saves the Movie with this TMDB ID unless it was saved in the last 15 minutes, and returns its
/// ID, or None when TMDB doesn't know it.
async fn save_movie(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    tmdb_id: TmdbId,
) -> anyhow::Result<Option<ContentId>> {
    let movie = ExternalContentId::Movie(tmdb_id);
    super::save_if_stale(db, metadata_providers, &movie, SAVE_AGAIN_AFTER).await
}

/// Saves the TV Show with this TMDB ID, with its TV Show Episodes, unless it was saved in the last
/// 15 minutes, and returns its ID, or None when TMDB doesn't know it.
async fn save_tv_show(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    tmdb_id: TmdbId,
) -> anyhow::Result<Option<ContentId>> {
    let tv_show = ExternalContentId::TvShow(tmdb_id);
    super::save_if_stale(db, metadata_providers, &tv_show, SAVE_AGAIN_AFTER).await
}
