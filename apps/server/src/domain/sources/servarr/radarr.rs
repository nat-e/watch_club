//! Radarr's own calls: the Movies WatchClub asks it to download, their downloads, and the files of
//! the Movies it downloaded.

use std::collections::{HashMap, HashSet};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use tracing::Level;

use super::{
    CommonServarrConfiguration, DownloadState, ITEMS_PER_CALL, LIBRARY_TIMEOUT, RequestedDownloads,
    ServarrAppKind, ServarrImportCandidate, ServarrItemId, deletions, download_queue,
};
use crate::{
    api_client::ApiClient,
    domain::{
        contents::{
            matching::{MediaIdentity, MovieIdentity},
            metadata::TmdbId,
        },
        library::media_files::ImportCandidate,
    },
};

/// Returns the import candidates of the Radarr Source: the files of its Movies in its root folder
/// and on its quality profile, with their paths relative to it.
///
/// Radarr lists the Movies it knows, downloaded or not, with no paging, so the whole library comes
/// in one call, without the images.
pub(super) async fn list_import_candidates(
    api: &ApiClient,
    configuration: &CommonServarrConfiguration,
) -> anyhow::Result<Vec<ServarrImportCandidate>> {
    let movies: Vec<RadarrMovie> = api
        .get_required_within(
            "/movie",
            &[],
            &[("excludeLocalCovers", "true")],
            LIBRARY_TIMEOUT,
        )
        .await
        .context("failed to list the Movies of the Source's Radarr")?;

    Ok(movies
        .into_iter()
        .filter_map(|movie| movie.into_candidate(configuration))
        .collect())
}

/// Returns Radarr's ID of the Movie, after adding it in the Source's quality profile and root
/// folder, and searching for it, when Radarr doesn't have it.
///
/// A Movie Radarr already has keeps its own profile and folder, and its monitoring, as the Instance
/// Administrator set them.
pub(super) async fn find_or_add_movie(
    api: &ApiClient,
    configuration: &CommonServarrConfiguration,
    tmdb_id: TmdbId,
    title: &str,
) -> anyhow::Result<ServarrItemId> {
    let found: Vec<RadarrMovieId> = api
        .get_required("/movie", &[], &[("tmdbId", &tmdb_id.to_string())])
        .await
        .context("failed to look for the Movie in Radarr")?;
    if let Some(movie) = found.first() {
        return Ok(movie.id);
    }

    let new_movie = NewMovie {
        tmdb_id,
        title,
        quality_profile_id: configuration.quality_profile.id,
        root_folder_path: &configuration.root_folder_path,
        // Radarr never searches a Movie with no cinema, digital or disc date unless it's
        // announced
        minimum_availability: "announced",
        monitored: true,
        add_options: AddOptions {
            search_for_movie: true,
            monitor: "movieOnly",
        },
    };
    let added: RadarrMovieId = api
        .post("/movie", &new_movie)
        .await
        .context("failed to add the Movie to Radarr")?;
    tracing::event!(
        name: "sources.radarr.movie_added",
        Level::INFO,
        servarr.item_id = %added.id,
        "added a requested Movie to Radarr, which searches for it",
    );
    Ok(added.id)
}

/// Returns what Radarr shows of the Movies with these Radarr IDs: Downloaded once it has the file,
/// with the file when it's the Source's, or else what its download queue shows, or Deleted when it
/// has no such Movie. Leaves out the Movies it shows nothing of: no file and no download.
///
/// Radarr lists the files of 100 Movies at once, and its whole download queue, but has no call that
/// reads several Movies by ID, so it reads each Movie that isn't in the queue in its own call.
pub(super) async fn check_downloads(
    api: &ApiClient,
    configuration: &CommonServarrConfiguration,
    movie_ids: &[ServarrItemId],
) -> anyhow::Result<RequestedDownloads> {
    let mut with_file = HashSet::new();
    for batch in movie_ids.chunks(ITEMS_PER_CALL) {
        let movie_id_texts: Vec<String> = batch.iter().map(ToString::to_string).collect();
        let files_query: Vec<(&str, &str)> = movie_id_texts
            .iter()
            .map(|movie_id| ("movieId", movie_id.as_str()))
            .collect();
        let files: Vec<MovieFileOfMovie> = api
            .get_required("/moviefile", &[], &files_query)
            .await
            .context("failed to list the files of the Movies in Radarr")?;
        with_file.extend(files.into_iter().map(|file| file.movie_id));
    }

    let without_file: Vec<ServarrItemId> = movie_ids
        .iter()
        .copied()
        .filter(|movie_id| !with_file.contains(movie_id))
        .collect();
    // Only the Movies without a file can be downloading
    let queued =
        download_queue::check_downloads(api, ServarrAppKind::Radarr, &without_file).await?;
    let mut states: HashMap<ServarrItemId, DownloadState> = queued
        .into_iter()
        .map(|(movie_id, download)| (movie_id, download.into()))
        .collect();

    // The Movies with a file, for the file, and those Radarr shows nothing of, as it lists no file
    // for a Movie it no longer has rather than fail
    let mut missing_movie_ids = Vec::new();
    let mut candidates = Vec::with_capacity(with_file.len());
    for &movie_id in movie_ids {
        if states.contains_key(&movie_id) {
            continue;
        }
        let movie: Option<RadarrMovie> = api
            .get("/movie/{id}", &[&movie_id.to_string()], &[])
            .await
            .context("failed to read a Movie in Radarr")?;
        let Some(movie) = movie else {
            missing_movie_ids.push(movie_id);
            continue;
        };
        if with_file.contains(&movie_id) {
            states.insert(movie_id, DownloadState::Downloaded);
            candidates.extend(movie.into_candidate(configuration));
        }
    }

    let deleted_movie_ids = deletions::confirm_deleted_items(
        api,
        ServarrAppKind::Radarr,
        "/movie/{id}",
        &missing_movie_ids,
    )
    .await?;
    states.extend(
        deleted_movie_ids
            .into_iter()
            .map(|movie_id| (movie_id, DownloadState::Deleted)),
    );
    Ok(RequestedDownloads { states, candidates })
}

/// A Movie of a Radarr library, from `GET /movie`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RadarrMovie {
    id: ServarrItemId,
    tmdb_id: Option<u32>,
    imdb_id: Option<String>,
    title: Option<String>,
    /// 0 when Radarr doesn't know it
    year: Option<i16>,
    #[serde(default)]
    has_file: bool,
    quality_profile_id: Option<i32>,
    /// The folder Radarr downloads this Movie to, as Radarr sees it
    root_folder_path: Option<String>,
    movie_file: Option<RadarrMovieFile>,
}

/// The file Radarr downloaded for a Movie.
#[derive(Debug, Deserialize)]
struct RadarrMovieFile {
    /// Its path, as Radarr sees it
    path: Option<String>,
}

impl RadarrMovie {
    /// Returns the Movie's file as an import candidate of the Source, or None when it has none, or
    /// when it isn't the Source's: Radarr downloads the Movie to another root folder or on another
    /// quality profile, or keeps its file outside the root folder, where WatchClub doesn't look.
    fn into_candidate(
        self,
        configuration: &CommonServarrConfiguration,
    ) -> Option<ServarrImportCandidate> {
        if !self.has_file
            || !configuration.holds(self.root_folder_path.as_deref(), self.quality_profile_id)
        {
            return None;
        }
        let path = self.movie_file.as_ref()?.path.as_deref()?;
        let path = configuration.relative_path(path)?;

        Some(ServarrImportCandidate {
            item_id: self.id,
            candidate: ImportCandidate {
                path: path.to_owned(),
                identity: MediaIdentity::Movie(MovieIdentity {
                    tmdb_id: self.tmdb_id.map(TmdbId::new),
                    imdb_id: self.imdb_id.filter(|imdb_id| !imdb_id.is_empty()),
                    title: self.title,
                    year: self.year.filter(|&year| year > 0),
                }),
            },
        })
    }
}

/// A Movie of a Radarr library, from `GET /movie?tmdbId=…` or `POST /movie`, of which only its ID
/// matters.
#[derive(Debug, Deserialize)]
struct RadarrMovieId {
    id: ServarrItemId,
}

/// A Movie for Radarr to add, as `POST /movie` takes it. Radarr fills in the rest from its TMDB ID.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct NewMovie<'a> {
    tmdb_id: TmdbId,
    title: &'a str,
    quality_profile_id: i32,
    root_folder_path: &'a str,
    /// From when Radarr may download it, such as once it's `announced`
    minimum_availability: &'static str,
    monitored: bool,
    add_options: AddOptions,
}

/// What Radarr does once it adds a Movie.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AddOptions {
    search_for_movie: bool,
    /// What it monitors, such as only this Movie rather than its whole collection
    monitor: &'static str,
}

/// A file of a Movie, from `GET /moviefile`, of which only its Movie matters.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MovieFileOfMovie {
    /// Radarr's ID of its Movie
    movie_id: ServarrItemId,
}
