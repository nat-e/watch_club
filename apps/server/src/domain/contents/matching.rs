//! Matching: finding the Content and Media a file holds, from what the file says of them, at the
//! Metadata Provider of its Content Type.
//!
//! Movies and TV Show Episodes, at TMDB, Sports Events, at sportarr.net, and Books, at Hardcover. A
//! file says what it can of its Content: the Automation Apps give its IDs and title, or its author,
//! a file's path gives its title and year, or its author, and sometimes an ID, and a Source Request
//! gives the ID of the Content it asked for. Each step below runs when the file says what it needs
//! and the step before found no Content, as TMDB sometimes no longer knows an ID, such as a
//! duplicate it deleted. Then `episodes` finds a file's TV Show Episodes among its TV Show's.

mod episodes;

use jiff::{SignedDuration, civil::Date};

use super::{ContentId, ExternalContentId, MediaId, MediaType, metadata::MetadataProviders, store};
use crate::{
    db::Pool,
    domain::{
        accounts::preferences::Locale,
        contents::metadata::{HardcoverId, SportarrId, TmdbId},
    },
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
    SportsEvent(SportsEventIdentity),
    Ebook(BookIdentity),
}

impl MediaIdentity {
    /// Returns the Media Type of the Media the file holds, which tells how the Library reads it.
    pub const fn media_type(&self) -> MediaType {
        match self {
            Self::Movie(_) => MediaType::Movie,
            Self::TvShowEpisodes(_) => MediaType::TvShowEpisode,
            Self::SportsEvent(_) => MediaType::SportsEvent,
            Self::Ebook(_) => MediaType::Ebook,
        }
    }

    /// Names the file's Content by this External ID, such as a requested Content's, which matching
    /// tries first. A Content of another type than the file's Media can't be the file's, so its ID
    /// changes nothing.
    pub fn set_external_id(&mut self, external_content_id: ExternalContentId) {
        match (self, external_content_id) {
            (Self::Movie(movie), ExternalContentId::Movie(tmdb_id)) => {
                movie.tmdb_id = Some(tmdb_id);
            }
            (Self::TvShowEpisodes(episodes), ExternalContentId::TvShow(tmdb_id)) => {
                episodes.tv_show.tmdb_id = Some(tmdb_id);
            }
            (Self::SportsEvent(sports_event), ExternalContentId::SportsEvent(sportarr_id)) => {
                sports_event.sportarr_id = Some(sportarr_id);
            }
            (Self::Ebook(book), ExternalContentId::Book(hardcover_id)) => {
                book.hardcover_id = Some(hardcover_id);
            }
            _ => {}
        }
    }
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

/// What a file says of the Sports Event it holds, which finds it at sportarr.net, and of the Part
/// of it the file holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SportsEventIdentity {
    /// Such as `ev-369605`
    pub sportarr_id: Option<SportarrId>,
    pub title: Option<String>,
    /// The year it took place
    pub year: Option<i16>,
    /// The Part of it the file holds, such as a UFC event's Main Card, or None when it holds the
    /// whole Sports Event
    pub part: Option<PartIdentity>,
}

/// What a file says of the Part of a Sports Event it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartIdentity {
    /// From 1, in watching order, such as 3 for a UFC event's Main Card
    pub number: i32,
    /// Such as Main Card, which Sportarr gives
    pub name: Option<String>,
}

/// What a file says of the Book it holds the Ebook of, which finds the Book at Hardcover.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BookIdentity {
    /// The ID of its Source Request's Book, else the one Chaptarr gives the Book. A folder's ebooks
    /// have none
    pub hardcover_id: Option<HardcoverId>,
    /// Such as `Dune`, or `Frank Herbert - Dune` when a path gives no author apart
    pub title: Option<String>,
    /// Such as `Frank Herbert`: Chaptarr's name of the author, or the file's folder right under the
    /// Source's folder
    pub author: Option<String>,
}

/// A Part of a Media that a file holds.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MatchedPart {
    pub media_id: MediaId,
    /// From 1, in watching order
    pub number: i32,
    /// Its name from the file's Source, such as Sportarr's Main Card
    pub name: Option<String>,
}

/// Finds the Media that the identity describes at the Metadata Provider of their Content Type, and
/// returns the Parts of them the file holds, in watching order, or none when it's Unmatched.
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
                    name: None,
                })
                .into_iter()
                .collect())
        }
        MediaIdentity::TvShowEpisodes(episodes) => {
            match_tv_show_episodes(db, metadata_providers, episodes).await
        }
        MediaIdentity::SportsEvent(sports_event) => {
            let media_id = match_sports_event(db, metadata_providers, sports_event).await?;

            // A file that names no Part holds the whole Sports Event: its first Part, as a Movie's
            let part = media_id.map(|media_id| match &sports_event.part {
                Some(part) => MatchedPart {
                    media_id,
                    number: part.number,
                    name: part.name.clone(),
                },
                None => MatchedPart {
                    media_id,
                    number: 1,
                    name: None,
                },
            });
            Ok(part.into_iter().collect())
        }
        MediaIdentity::Ebook(book) => {
            let media_id = match_ebook(db, metadata_providers, book).await?;
            Ok(media_id
                .map(|media_id| MatchedPart {
                    media_id,
                    number: 1,
                    name: None,
                })
                .into_iter()
                .collect())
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
    store::find_one_media_id(db, movie_id).await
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
        && let Some(movie_id) =
            save(db, metadata_providers, ExternalContentId::Movie(tmdb_id)).await?
    {
        return Ok(Some(movie_id));
    }

    // 2. Else its IMDb ID, which TMDB says the Movie of
    if let Some(imdb_id) = &identity.imdb_id
        && let Some(tmdb_id) = tmdb.find_movie_by_imdb_id(imdb_id).await?
        && let Some(movie_id) =
            save(db, metadata_providers, ExternalContentId::Movie(tmdb_id)).await?
    {
        return Ok(Some(movie_id));
    }

    // 3. Else its title and year, which TMDB's search answers with its best match
    if let Some(title) = &identity.title
        && let Some(tmdb_id) = tmdb.find_movie_by_title(title, identity.year).await?
    {
        return save(db, metadata_providers, ExternalContentId::Movie(tmdb_id)).await;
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
        && let Some(tv_show_id) =
            save(db, metadata_providers, ExternalContentId::TvShow(tmdb_id)).await?
    {
        return Ok(Some(tv_show_id));
    }

    // 2. Else its TVDB ID, which Sonarr always gives
    if let Some(tvdb_id) = identity.tvdb_id
        && let Some(tmdb_id) = tmdb.find_tv_show_by_tvdb_id(tvdb_id).await?
        && let Some(tv_show_id) =
            save(db, metadata_providers, ExternalContentId::TvShow(tmdb_id)).await?
    {
        return Ok(Some(tv_show_id));
    }

    // 3. Else its IMDb ID
    if let Some(imdb_id) = &identity.imdb_id
        && let Some(tmdb_id) = tmdb.find_tv_show_by_imdb_id(imdb_id).await?
        && let Some(tv_show_id) =
            save(db, metadata_providers, ExternalContentId::TvShow(tmdb_id)).await?
    {
        return Ok(Some(tv_show_id));
    }

    // 4. Else its title and year, which TMDB's search answers with its best match
    if let Some(title) = &identity.title
        && let Some(tmdb_id) = tmdb.find_tv_show_by_title(title, identity.year).await?
    {
        return save(db, metadata_providers, ExternalContentId::TvShow(tmdb_id)).await;
    }

    Ok(None)
}

/// Finds the Sports Event that the identity describes at sportarr.net, by its sportarr.net ID, else
/// its title and year, saves it unless it was saved in the last 15 minutes, and returns its Media,
/// or None when no step finds it.
async fn match_sports_event(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    identity: &SportsEventIdentity,
) -> anyhow::Result<Option<MediaId>> {
    let Some(sports_event_id) = find_sports_event(db, metadata_providers, identity).await? else {
        return Ok(None);
    };

    // The Sports Event's one Media, which saving the Sports Event created
    store::find_one_media_id(db, sports_event_id).await
}

/// Finds the Sports Event that the identity describes at sportarr.net, saves it unless it was saved
/// in the last 15 minutes, and returns its ID, or None when no step finds it.
async fn find_sports_event(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    identity: &SportsEventIdentity,
) -> anyhow::Result<Option<ContentId>> {
    // 1. The sportarr.net ID the file names, which Sportarr always gives
    if let Some(sportarr_id) = &identity.sportarr_id
        && let Some(sports_event_id) = save(
            db,
            metadata_providers,
            ExternalContentId::SportsEvent(sportarr_id.clone()),
        )
        .await?
    {
        return Ok(Some(sports_event_id));
    }

    // 2. Else its title and year, as file names often have no ID
    if let Some(title) = &identity.title
        && let Some(sportarr_id) = metadata_providers
            .sportarr
            .find_sports_event_by_title(title, identity.year)
            .await?
    {
        return save(
            db,
            metadata_providers,
            ExternalContentId::SportsEvent(sportarr_id),
        )
        .await;
    }

    Ok(None)
}

/// Finds the Book that the identity describes at Hardcover, by its Hardcover ID, else its title and
/// author, saves it unless it was saved in the last 15 minutes, and returns its Ebook, or None when
/// no step finds it.
async fn match_ebook(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    identity: &BookIdentity,
) -> anyhow::Result<Option<MediaId>> {
    let Some(book_id) = find_book(db, metadata_providers, identity).await? else {
        return Ok(None);
    };

    // The Book's one Media, which saving the Book created
    store::find_one_media_id(db, book_id).await
}

/// Finds the Book that the identity describes at Hardcover, saves it unless it was saved in the
/// last 15 minutes, and returns its ID, or None when no step finds it.
async fn find_book(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    identity: &BookIdentity,
) -> anyhow::Result<Option<ContentId>> {
    // 1. The Hardcover ID its Source Request or Chaptarr gives, which saves a search
    if let Some(hardcover_id) = identity.hardcover_id
        && let Some(book_id) = save(
            db,
            metadata_providers,
            ExternalContentId::Book(hardcover_id),
        )
        .await?
    {
        return Ok(Some(book_id));
    }

    // 2. Else its title and author, which a file whose path gives no title doesn't have
    if let Some(title) = &identity.title
        && let Some(hardcover_id) = metadata_providers
            .hardcover
            .find_book_by_title(title, identity.author.as_deref())
            .await?
    {
        return save(
            db,
            metadata_providers,
            ExternalContentId::Book(hardcover_id),
        )
        .await;
    }

    Ok(None)
}

/// Saves the Content unless it was saved in the last 15 minutes, with its Media, such as a TV
/// Show's Episodes, and returns its ID, or None when its Metadata Provider doesn't know it.
async fn save(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    external_content_id: ExternalContentId,
) -> anyhow::Result<Option<ContentId>> {
    super::save_if_stale(
        db,
        metadata_providers,
        &external_content_id,
        SAVE_AGAIN_AFTER,
    )
    .await
}
