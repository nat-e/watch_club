//! Radarr's own calls: the Movies WatchClub asks it to download, their downloads, and the files of
//! the Movies it downloaded.

use std::collections::HashMap;

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize, de::IgnoredAny};
use serde_json::json;
use tracing::Level;

use super::{
    DownloadState, LIBRARY_TIMEOUT, ServarrApp, ServarrConfiguration, ServarrItemId, SourceId,
};
use crate::{
    api_client::{ApiClient, HttpClient},
    db::Pool,
    domain::{
        contents::{
            matching::{MediaIdentity, MovieIdentity},
            metadata::TmdbId,
        },
        library::media_files::ImportCandidate,
        sources::{self, Source},
    },
    utils::encryption::EncryptionKey,
};

/// The most Movies whose files one call asks Radarr for. Their IDs go in the URL, whose first line
/// Radarr limits to 8 KB: 100 IDs take about 1.5 KB
const MOVIE_FILES_BATCH_SIZE: usize = 100;

/// Returns the import candidates of the Radarr Source: the files of its Movies in its root folder
/// and on its quality profile, with their paths relative to it.
///
/// Radarr lists the Movies it knows, downloaded or not, with no paging, so the whole library comes
/// in one call, without the images.
#[tracing::instrument(skip_all, fields(source.id = %id))]
pub(in crate::domain::sources) async fn list_import_candidates(
    db: &Pool,
    encryption_key: &EncryptionKey,
    http_client: &HttpClient,
    id: SourceId,
    configuration: &ServarrConfiguration,
) -> anyhow::Result<Vec<ImportCandidate>> {
    let api = super::saved_app_api(
        db,
        encryption_key,
        http_client,
        id,
        ServarrApp::Radarr,
        &configuration.url,
    )
    .await?;

    let movies: Vec<RadarrMovie> = api
        .get_required_within(
            "/movie",
            &[],
            &[("excludeLocalCovers", "true")],
            LIBRARY_TIMEOUT,
        )
        .await
        .context("failed to list the Movies of the Source's Radarr")?;

    let candidates: Vec<_> = movies
        .into_iter()
        .filter_map(|movie| movie.into_candidate(configuration))
        .collect();
    tracing::event!(
        name: "sources.radarr.listed",
        Level::INFO,
        import.candidates = candidates.len(),
        "listed the files of the Source's Radarr",
    );

    Ok(candidates)
}

/// Returns the file of the Movie with this Radarr ID as an import candidate of the Radarr Source,
/// as `list_import_candidates` lists it, or None when Radarr doesn't have the Movie, when its file
/// isn't the Source's, and when WatchClub doesn't import videos in its format.
#[tracing::instrument(skip_all, fields(source.id = %id, servarr.item_id = %movie_id))]
pub(in crate::domain::sources) async fn movie_candidate(
    db: &Pool,
    encryption_key: &EncryptionKey,
    http_client: &HttpClient,
    id: SourceId,
    configuration: &ServarrConfiguration,
    movie_id: ServarrItemId,
) -> anyhow::Result<Option<ImportCandidate>> {
    let api = super::saved_app_api(
        db,
        encryption_key,
        http_client,
        id,
        ServarrApp::Radarr,
        &configuration.url,
    )
    .await?;

    let movie: Option<RadarrMovie> = api
        .get("/movie/{id}", &[&movie_id.to_string()], &[])
        .await
        .context("failed to read the Movie in Radarr")?;
    Ok(movie
        .and_then(|movie| movie.into_candidate(configuration))
        .filter(super::holds_a_video))
}

/// Returns a client of the Radarr Source's API, with the Source's configuration, as they're saved.
pub(super) async fn connect(
    db: &Pool,
    encryption_key: &EncryptionKey,
    http_client: &HttpClient,
    id: SourceId,
) -> anyhow::Result<(ApiClient, ServarrConfiguration)> {
    let Some(Source::Servarr {
        app: ServarrApp::Radarr,
        configuration,
        ..
    }) = sources::get(db, id).await?
    else {
        bail!("there's no Radarr Source with this ID");
    };
    let api = super::saved_app_api(
        db,
        encryption_key,
        http_client,
        id,
        ServarrApp::Radarr,
        &configuration.url,
    )
    .await?;
    Ok((api, configuration))
}

/// Returns Radarr's ID of the Movie, after adding it in the Source's quality profile and root
/// folder, and searching for it, when Radarr doesn't have it.
///
/// A Movie Radarr already has keeps its own profile and folder, and its monitoring, as the Instance
/// Administrator set them.
pub(super) async fn find_or_add_movie(
    api: &ApiClient,
    configuration: &ServarrConfiguration,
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

/// Returns the Download State of each of these Movies that Radarr shows one of: Downloaded once it
/// has its file, or else what its entries in Radarr's download queue show, which it asks Radarr to
/// refresh while one downloads. Leaves out the Movies it shows nothing of: no file and no entry, or
/// no such Movie.
///
/// Its calls don't grow with the Movies: Radarr lists the files of many Movies at once, and its
/// whole download queue, which only holds what it downloads.
pub(super) async fn download_states(
    api: &ApiClient,
    movie_ids: &[ServarrItemId],
) -> anyhow::Result<HashMap<ServarrItemId, DownloadState>> {
    let mut states = HashMap::with_capacity(movie_ids.len());
    for batch in movie_ids.chunks(MOVIE_FILES_BATCH_SIZE) {
        let movie_id_texts: Vec<String> = batch.iter().map(ToString::to_string).collect();
        let files_query: Vec<(&str, &str)> = movie_id_texts
            .iter()
            .map(|movie_id| ("movieId", movie_id.as_str()))
            .collect();
        let files: Vec<MovieFileOfMovie> = api
            .get_required("/moviefile", &[], &files_query)
            .await
            .context("failed to list the files of the Movies in Radarr")?;
        for file in files {
            states.insert(file.movie_id, DownloadState::Downloaded);
        }
    }

    // Only the Movies without a file can be downloading
    let without_file: Vec<ServarrItemId> = movie_ids
        .iter()
        .copied()
        .filter(|movie_id| !states.contains_key(movie_id))
        .collect();
    if without_file.is_empty() {
        return Ok(states);
    }

    let entries: Vec<QueueEntry> = api
        .get_required("/queue/details", &[], &[])
        .await
        .context("failed to read Radarr's download queue")?;
    let mut entries_by_movie: HashMap<ServarrItemId, Vec<QueueEntry>> =
        HashMap::with_capacity(entries.len());
    for entry in entries {
        if let Some(movie_id) = entry.movie_id {
            entries_by_movie.entry(movie_id).or_default().push(entry);
        }
    }

    let mut is_downloading = false;
    for movie_id in without_file {
        let Some(entries) = entries_by_movie.get(&movie_id) else {
            continue;
        };
        let Some(first_entry) = entries.first() else {
            continue;
        };
        let state = if entries.iter().any(QueueEntry::is_stuck) {
            DownloadState::NeedsAttention
        } else {
            is_downloading = true;
            DownloadState::Downloading {
                percent: first_entry.downloaded_percent(),
            }
        };
        states.insert(movie_id, state);
    }

    if is_downloading {
        refresh_downloads(api).await;
    }
    Ok(states)
}

/// Asks Radarr to read its download client's progress now, which it does every minute or two
/// otherwise, so that the next check is current. It answers at once, and runs the command later. A
/// failure is only logged: the check goes on with the progress Radarr has.
async fn refresh_downloads(api: &ApiClient) {
    let refreshed = api
        .post::<IgnoredAny>("/command", &json!({ "name": "RefreshMonitoredDownloads" }))
        .await;
    if let Err(error) = refreshed {
        tracing::event!(
            name: "sources.radarr.refresh_failed",
            Level::WARN,
            exception.message = %format_args!("{:#}", anyhow::Error::from(error)),
            "failed to ask Radarr to refresh its downloads",
        );
    }
}

/// A Movie of a Radarr library, from `GET /movie`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RadarrMovie {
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
    fn into_candidate(self, configuration: &ServarrConfiguration) -> Option<ImportCandidate> {
        if !self.has_file
            || !configuration.holds(self.root_folder_path.as_deref(), self.quality_profile_id)
        {
            return None;
        }
        let path = self.movie_file.as_ref()?.path.as_deref()?;
        let path = configuration.relative_path(path)?;

        Some(ImportCandidate {
            path: path.to_owned(),
            identity: MediaIdentity::Movie(MovieIdentity {
                tmdb_id: self.tmdb_id.map(TmdbId::new),
                imdb_id: self.imdb_id.filter(|imdb_id| !imdb_id.is_empty()),
                title: self.title,
                year: self.year.filter(|&year| year > 0),
            }),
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

/// An entry of Radarr's download queue, from `GET /queue/details`: a download.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct QueueEntry {
    /// Radarr's ID of the Movie it downloads, or None for a download Radarr doesn't tie to one
    movie_id: Option<ServarrItemId>,
    /// Such as `downloading`, `warning` or `failed`
    status: String,
    /// What Radarr makes of the download, `ok`, `warning` or `error`, such as a warning when it
    /// can't import a file it downloaded
    tracked_download_status: Option<String>,
    /// In bytes
    size: f64,
    /// In bytes. Radarr is renaming it from `sizeleft`
    #[serde(alias = "sizeleft")]
    size_left: f64,
}

impl QueueEntry {
    /// Returns whether the download needs the Instance Administrator, as when it failed, the
    /// download client can't be reached, or Radarr can't import its file.
    fn is_stuck(&self) -> bool {
        let is_status_stuck = matches!(
            self.status.as_str(),
            "warning" | "failed" | "downloadClientUnavailable"
        );
        let is_tracking_stuck = matches!(
            self.tracked_download_status.as_deref(),
            Some("warning" | "error")
        );
        is_status_stuck || is_tracking_stuck
    }

    /// Returns how much of the download is done, in percent.
    fn downloaded_percent(&self) -> u8 {
        if self.size <= 0.0 {
            return 0;
        }
        let percent = ((self.size - self.size_left) / self.size * 100.0).clamp(0.0, 100.0);
        // Between 0 and 100, so it fits
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let percent = percent.floor() as u8;
        percent
    }
}
