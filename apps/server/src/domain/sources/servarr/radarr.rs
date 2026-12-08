//! Radarr's own calls: the Movies WatchClub asks it to download, their downloads, and the files of
//! the Movies it downloaded.

use std::time::Duration;

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize, de::IgnoredAny};
use serde_json::json;
use sqlx_otel::QueryAnnotateExt;
use tracing::Level;

use super::{DownloadState, ServarrApp, ServarrConfiguration, ServarrItemId, SourceId};
use crate::{
    api_client::{ApiClient, ApiCredentials, HttpClient},
    db::Pool,
    domain::{
        contents::{matching::MovieIdentity, metadata::TmdbId},
        library::media_files::ImportCandidate,
        sources::{self, Source},
    },
    utils::encryption::{EncryptedSecret, EncryptionKey},
};

/// The time Radarr has to answer with its library, which has no paging: a large one takes over
/// 10 s, the time other calls get
const LIBRARY_TIMEOUT: Duration = Duration::from_secs(60);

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
    let api = api(db, encryption_key, http_client, id, configuration).await?;

    let movies: Vec<RadarrMovie> = api
        .get_required_within(
            "/movie",
            &[],
            &[("excludeLocalCovers", "true")],
            LIBRARY_TIMEOUT,
        )
        .await
        .context("failed to list the Movies of the Source's Radarr")?;

    let root_folder = configuration.root_folder_path.trim_end_matches('/');
    let candidates: Vec<_> = movies
        .into_iter()
        .filter(|movie| movie.is_in(root_folder, configuration.quality_profile.id))
        .filter_map(|movie| movie.into_candidate(root_folder))
        .collect();
    tracing::event!(
        name: "sources.radarr.listed",
        Level::INFO,
        import.candidates = candidates.len(),
        "listed the files of the Source's Radarr",
    );

    Ok(candidates)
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
    let api = api(db, encryption_key, http_client, id, &configuration).await?;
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

/// Returns the Movie's Download State: Downloaded once it has its file, or else what its entries in
/// Radarr's download queue show, which it asks Radarr to refresh while it downloads. Returns None
/// when Radarr shows nothing: no file and no entry, or no such Movie.
pub(super) async fn download_state(
    api: &ApiClient,
    movie_id: ServarrItemId,
) -> anyhow::Result<Option<DownloadState>> {
    let movie_id = movie_id.to_string();
    let movie: Option<MovieFileStatus> = api
        .get("/movie/{id}", &[&movie_id], &[])
        .await
        .context("failed to read the Movie in Radarr")?;
    let Some(movie) = movie else {
        return Ok(None);
    };
    if movie.has_file {
        return Ok(Some(DownloadState::Downloaded));
    }

    let entries: Vec<QueueEntry> = api
        .get_required("/queue/details", &[], &[("movieId", &movie_id)])
        .await
        .context("failed to read Radarr's download queue")?;
    let Some(first_entry) = entries.first() else {
        return Ok(None);
    };
    if entries.iter().any(QueueEntry::is_stuck) {
        return Ok(Some(DownloadState::NeedsAttention));
    }

    // Radarr reads its download client's progress every minute or two: asking it to read it now
    // makes the next check current. It answers at once, and runs the command later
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

    Ok(Some(DownloadState::Downloading {
        percent: first_entry.downloaded_percent(),
    }))
}

/// Returns a client of the Radarr Source's API, with its saved API key.
async fn api(
    db: &Pool,
    encryption_key: &EncryptionKey,
    http_client: &HttpClient,
    id: SourceId,
    configuration: &ServarrConfiguration,
) -> anyhow::Result<ApiClient> {
    let api_key = saved_api_key(db, encryption_key, id).await?;
    let credentials =
        ApiCredentials::api_key(&api_key).context("the Source's API key is invalid")?;
    Ok(ApiClient::new(
        http_client,
        configuration.url.join(ServarrApp::Radarr.api_path()),
        credentials,
    ))
}

/// Returns the Source's API key, decrypted to call Radarr.
async fn saved_api_key(
    db: &Pool,
    encryption_key: &EncryptionKey,
    id: SourceId,
) -> anyhow::Result<secrecy::SecretString> {
    let encrypted = sqlx::query_scalar!(
        r#"
        SELECT api_key_encrypted AS "api_key!: EncryptedSecret"
        FROM sources
        WHERE id = $1 AND source_type = 'radarr'
        "#,
        id as SourceId,
    )
    .with_operation("SELECT", "sources")
    .fetch_optional(db)
    .await
    .context("failed to find the Radarr Source's API key")?
    .context("the Radarr Source is gone")?;

    encryption_key
        .decrypt(&encrypted)
        .context("failed to decrypt the Radarr Source's API key, which has to be entered again")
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
    /// Returns whether the Movie's file belongs to a Source with this root folder and quality
    /// profile. Radarr's other Movies belong to another Source, or aren't downloaded.
    fn is_in(&self, root_folder: &str, quality_profile_id: i32) -> bool {
        self.has_file
            && self.quality_profile_id == Some(quality_profile_id)
            && self
                .root_folder_path
                .as_deref()
                .is_some_and(|folder| folder.trim_end_matches('/') == root_folder)
    }

    /// Returns the Movie's file as an import candidate, or None when Radarr keeps it outside the
    /// root folder, where WatchClub doesn't look.
    fn into_candidate(self, root_folder: &str) -> Option<ImportCandidate> {
        let path = self.movie_file.as_ref()?.path.as_deref()?;
        let path = path.strip_prefix(&format!("{root_folder}/"))?;

        Some(ImportCandidate {
            path: path.to_owned(),
            identity: MovieIdentity {
                tmdb_id: self.tmdb_id.map(TmdbId::new),
                imdb_id: self.imdb_id.filter(|imdb_id| !imdb_id.is_empty()),
                title: self.title,
                year: self.year.filter(|&year| year > 0),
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

/// Whether Radarr has a Movie's file, from `GET /movie/{id}`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MovieFileStatus {
    #[serde(default)]
    has_file: bool,
}

/// An entry of Radarr's download queue, from `GET /queue/details`: a download of the Movie.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct QueueEntry {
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
