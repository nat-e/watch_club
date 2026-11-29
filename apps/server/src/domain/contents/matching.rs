//! Matching: finding the Content and Media a file holds, from what the file says of them, at the
//! Metadata Provider of its Content Type.
//!
//! Only Movies for now. A file says what it can of its Movie: Radarr gives its TMDB ID, IMDb ID,
//! title and year, and a file's name gives its title and year, and sometimes an ID. Each step
//! below runs when the file says what it needs and the step before found no Movie, as TMDB
//! sometimes no longer knows an ID, such as a duplicate it deleted.

use jiff::SignedDuration;

use super::{ContentId, ExternalContentId, MediaId, metadata::MetadataProviders, store};
use crate::{db::Pool, domain::contents::metadata::TmdbId};

/// The time after which matching saves a Movie again: an import of all of a Source's files then
/// saves each of its Movies again, while the files of one Movie fetch it once
const SAVE_AGAIN_AFTER: SignedDuration = SignedDuration::from_mins(15);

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

/// Finds the Movie that the identity describes at TMDB, by its TMDB ID, else its IMDb ID, else its
/// title and year, saves it unless it was saved in the last 15 minutes, and returns its Media, or
/// None when no step finds it.
#[tracing::instrument(skip_all)]
pub async fn match_movie(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    identity: &MovieIdentity,
) -> anyhow::Result<Option<MediaId>> {
    let Some(content_id) = find_movie(db, metadata_providers, identity).await? else {
        return Ok(None);
    };

    store::find_movie_media_id(db, content_id).await
}

/// Returns the ID of the saved Movie the identity describes, from the first step that finds it.
async fn find_movie(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    identity: &MovieIdentity,
) -> anyhow::Result<Option<ContentId>> {
    if let Some(tmdb_id) = identity.tmdb_id
        && let Some(content_id) = save_movie(db, metadata_providers, tmdb_id).await?
    {
        return Ok(Some(content_id));
    }

    if let Some(imdb_id) = &identity.imdb_id
        && let Some(tmdb_id) = metadata_providers
            .tmdb
            .find_movie_by_imdb_id(imdb_id)
            .await?
        && let Some(content_id) = save_movie(db, metadata_providers, tmdb_id).await?
    {
        return Ok(Some(content_id));
    }

    if let Some(title) = &identity.title
        && let Some(tmdb_id) = metadata_providers
            .tmdb
            .find_movie_by_title(title, identity.year)
            .await?
        && let Some(content_id) = save_movie(db, metadata_providers, tmdb_id).await?
    {
        return Ok(Some(content_id));
    }

    Ok(None)
}

/// Saves the Movie with this TMDB ID unless it was saved in the last 15 minutes, and returns its
/// ID, or None when TMDB no longer knows it.
async fn save_movie(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    tmdb_id: TmdbId,
) -> anyhow::Result<Option<ContentId>> {
    let movie = ExternalContentId::Movie(tmdb_id);
    super::save_if_stale(db, metadata_providers, &movie, SAVE_AGAIN_AFTER).await
}
