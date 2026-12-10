//! Radarr, Sonarr and Sportarr Sources: their app, their Source Configuration, creating and updating
//! them, and the connection test that checks the app at a URL takes an API key and lists the
//! quality profiles and root folders the Instance Administrator chooses from. `client` calls the
//! app to set up a Source, and `radarr`, `sonarr` and `sportarr` list the files of a Source's
//! Content. They also download the Content that Content Requests ask for: Radarr's Movies, for now.

mod client;
pub(super) mod radarr;
pub(super) mod sonarr;
pub(super) mod sportarr;

use std::{
    collections::HashMap,
    fmt::{self, Display, Formatter},
    path::Path,
    time::Duration,
};

use anyhow::Context;
use reqwest::StatusCode;
use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use sqlx_otel::QueryAnnotateExt;
use tracing::Level;
use utoipa::ToSchema;

use self::client::ServarrClient;
use super::{Source, SourceId, SourceType, UpdateSourceError};
use crate::{
    api_client::{ApiClient, ApiCredentials, ApiCredentialsError, ApiUrl, ApiUrlError, HttpClient},
    db::Pool,
    domain::{
        contents::{MediaType, metadata::TmdbId},
        library::{media_files::ImportCandidate, tracks},
    },
    utils::{
        encryption::{EncryptedSecret, EncryptionKey},
        filesystem::AbsoluteFolder,
    },
};

/// The time an app has to answer with a list as large as its whole library, which Radarr, Sonarr and
/// Sportarr don't page: a large one takes over 10 s, the time other calls get
const LIBRARY_TIMEOUT: Duration = Duration::from_secs(60);

/// One of the apps that a Source can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ServarrApp {
    Radarr,
    Sonarr,
    Sportarr,
}

impl ServarrApp {
    /// Returns its name, as it calls itself.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Radarr => "Radarr",
            Self::Sonarr => "Sonarr",
            Self::Sportarr => "Sportarr",
        }
    }

    /// Returns the Media Type of the files it downloads.
    pub const fn media_type(self) -> MediaType {
        match self {
            Self::Radarr => MediaType::Movie,
            Self::Sonarr => MediaType::TvShowEpisode,
            Self::Sportarr => MediaType::SportsEvent,
        }
    }

    /// Returns the files the app has for its Source, which an import brings in: the Movies,
    /// TV Show Episodes or Sports Events it downloaded, each with what it says they hold.
    ///
    /// An app downloads a Content in whatever format it finds, so the videos WatchClub doesn't
    /// import are left out here, as a Filesystem Source's folder leaves them out.
    pub(super) async fn list_import_candidates(
        self,
        db: &Pool,
        encryption_key: &EncryptionKey,
        http_client: &HttpClient,
        source_id: SourceId,
        configuration: &ServarrConfiguration,
    ) -> anyhow::Result<Vec<ImportCandidate>> {
        let candidates = match self {
            Self::Radarr => {
                radarr::list_import_candidates(
                    db,
                    encryption_key,
                    http_client,
                    source_id,
                    configuration,
                )
                .await
            }
            Self::Sonarr => {
                sonarr::list_import_candidates(
                    db,
                    encryption_key,
                    http_client,
                    source_id,
                    configuration,
                )
                .await
            }
            Self::Sportarr => {
                sportarr::list_import_candidates(
                    db,
                    encryption_key,
                    http_client,
                    source_id,
                    configuration,
                )
                .await
            }
        }?;

        Ok(candidates.into_iter().filter(holds_a_video).collect())
    }

    /// Returns the segments of its API's path under its URL, such as `api/v3`. Sportarr's own API,
    /// rather than the copy of Sonarr's it also has, which says it's Sonarr.
    const fn api_path(self) -> &'static [&'static str] {
        match self {
            Self::Radarr | Self::Sonarr => &["api", "v3"],
            Self::Sportarr => &["api"],
        }
    }

    /// Returns its oldest version that WatchClub works with: Radarr lists the files of several
    /// Movies in one call from 5.3, Sonarr lists episodes with their files from 4.0.10, and Sportarr
    /// 4.1.12 is the oldest WatchClub was tested with.
    pub const fn minimum_version(self) -> AppVersion {
        match self {
            Self::Radarr => AppVersion::new(5, 3, 0),
            Self::Sonarr => AppVersion::new(4, 0, 10),
            Self::Sportarr => AppVersion::new(4, 1, 12),
        }
    }
}

/// A version of an app, its first three numbers, such as 4.0.10 for Sonarr `4.0.10.2544`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AppVersion {
    major: u32,
    minor: u32,
    patch: u32,
}

impl AppVersion {
    const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    /// Reads a version as the apps write it, such as `6.2.1.10461`, from its first numbers, or
    /// returns None when it doesn't start with two.
    fn parse(text: &str) -> Option<Self> {
        let mut numbers = text.split('.').map(str::parse::<u32>);
        let major = numbers.next()?.ok()?;
        let minor = numbers.next()?.ok()?;
        let patch = numbers.next().unwrap_or(Ok(0)).ok()?;
        Some(Self::new(major, minor, patch))
    }
}

/// Writes it as people do, without a last 0, such as `5.3` or `4.0.10`.
impl Display for AppVersion {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        let Self {
            major,
            minor,
            patch,
        } = self;
        if *patch == 0 {
            write!(formatter, "{major}.{minor}")
        } else {
            write!(formatter, "{major}.{minor}.{patch}")
        }
    }
}

/// A quality profile of an app: the quality it downloads requested Content in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct QualityProfile {
    /// The app's ID of the profile
    pub id: i32,
    pub name: String,
}

/// The Source Configuration of a Radarr, Sonarr or Sportarr Source, without its API key: WatchClub
/// keeps it encrypted, and only decrypts it to call the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServarrConfiguration {
    /// The address WatchClub calls the app at, with its API under it
    pub url: ApiUrl,
    /// The quality the app downloads requested Content in
    pub quality_profile: QualityProfile,
    /// The folder the app downloads requested Content to, as the app sees it
    pub root_folder_path: String,
    /// The root folder, as WatchClub sees it when that's another path, such as in Docker
    pub local_root_folder_path: Option<AbsoluteFolder>,
}

impl ServarrConfiguration {
    /// Returns whether Content that the app downloads to this root folder, in this quality profile,
    /// belongs to the Source. The app's other Content belongs to other Sources.
    fn holds(&self, root_folder_path: Option<&str>, quality_profile_id: Option<i32>) -> bool {
        quality_profile_id == Some(self.quality_profile.id)
            && root_folder_path
                .is_some_and(|folder| folder.trim_end_matches('/') == self.root_folder())
    }

    /// Returns the path of a file, as the app sees it, relative to the Source's root folder, or None
    /// when the app keeps it outside, where WatchClub doesn't look.
    fn relative_path<'a>(&self, path: &'a str) -> Option<&'a str> {
        path.strip_prefix(self.root_folder())?.strip_prefix('/')
    }

    /// Returns the root folder, as the app sees it, without a trailing slash.
    fn root_folder(&self) -> &str {
        self.root_folder_path.trim_end_matches('/')
    }
}

/// The quality profiles and root folders of a Radarr, Sonarr or Sportarr app, which the Instance
/// Administrator chooses a Source's from.
#[derive(Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct ServarrChoices {
    pub quality_profiles: Vec<QualityProfile>,
    /// The paths of its root folders, as it sees them, such as `/movies`
    pub root_folders: Vec<String>,
}

/// The ID an app gives a Content it downloads, such as Radarr's ID of a Movie.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(transparent)]
pub struct ServarrItemId(i32);

impl ServarrItemId {
    pub const fn new(id: i32) -> Self {
        Self(id)
    }
}

impl Display for ServarrItemId {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// What an app shows of the download of a Content WatchClub asked it for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadState {
    /// In its download client, with how much is done, from 0 to 100
    Downloading { percent: u8 },
    /// The app has its file
    Downloaded,
    /// Stuck, such as when the download failed or the download client can't be reached: the
    /// Instance Administrator has to look into it
    NeedsAttention,
}

/// The reason WatchClub can't use a Source's app: which of its URL and API key the Instance
/// Administrator has to change, or that the app has to be updated. The logs say why the URL or API
/// key is wrong.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum TestConnectionError {
    /// It isn't an http or https URL, nothing answers there, or what answers isn't the app the
    /// Source expects, or answers with an error
    #[error("the URL doesn't lead to the app's API")]
    InvalidUrl,
    /// It can't go in a request, WatchClub can't decrypt the saved one, or the app rejects it
    #[error("there's no API key the app takes")]
    InvalidApiKey,
    /// The app's version is older than its `ServarrApp::minimum_version`, or WatchClub can't read
    /// it
    #[error("the app is version {version}, older than {minimum_version}")]
    UnsupportedVersion {
        /// As the app gives it, such as `5.2.6.8376`
        version: String,
        minimum_version: AppVersion,
    },
}

/// The reason the connection to a Radarr, Sonarr or Sportarr Source's app wasn't tested.
#[derive(Debug, thiserror::Error)]
pub enum TestSavedConnectionError {
    /// There's no Radarr, Sonarr or Sportarr Source with the ID
    #[error("no such Radarr, Sonarr or Sportarr Source")]
    NotFound,
    #[error(transparent)]
    Connection(#[from] TestConnectionError),
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// Creates a Source of the app with the configuration, which keeps the API key encrypted with
/// `encryption_key`, and returns it.
#[tracing::instrument(skip_all, fields(servarr.app = app.name()))]
pub async fn create(
    db: &Pool,
    encryption_key: &EncryptionKey,
    app: ServarrApp,
    configuration: ServarrConfiguration,
    api_key: &SecretString,
) -> anyhow::Result<Source> {
    let api_key = encryption_key.encrypt(api_key);
    let id = sqlx::query_scalar!(
        r#"
        INSERT INTO sources (
            source_type, media_type, url, api_key_encrypted, quality_profile_id,
            quality_profile_name, root_folder_path, local_root_folder_path
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        RETURNING id
        "#,
        SourceType::from(app),
        app.media_type(),
        configuration.url.as_str(),
        &api_key as &EncryptedSecret,
        configuration.quality_profile.id,
        configuration.quality_profile.name,
        configuration.root_folder_path,
        configuration.local_root_folder_path.as_ref() as Option<&AbsoluteFolder>,
    )
    .with_operation("INSERT", "sources")
    .fetch_one(db)
    .await
    .context("failed to create the app's Source")?;

    Ok(Source::Servarr {
        id,
        app,
        configuration,
    })
}

/// Gives the Radarr, Sonarr or Sportarr Source with this ID the configuration, and the API key
/// encrypted with `encryption_key`, or keeps its saved one without, and returns it. The Source keeps
/// its app.
#[tracing::instrument(skip_all, fields(source.id = %id))]
pub async fn update(
    db: &Pool,
    encryption_key: &EncryptionKey,
    id: SourceId,
    configuration: ServarrConfiguration,
    api_key: Option<&SecretString>,
) -> Result<Source, UpdateSourceError> {
    let api_key = api_key.map(|api_key| encryption_key.encrypt(api_key));
    // Without a new API key, `COALESCE` keeps the one in the row as it is when Postgres writes it,
    // rather than the one the caller read before: a key that another request saved meanwhile stays
    let source_type = sqlx::query_scalar!(
        r#"
        UPDATE sources
        SET url = $2,
            api_key_encrypted = COALESCE($3, api_key_encrypted),
            quality_profile_id = $4,
            quality_profile_name = $5,
            root_folder_path = $6,
            local_root_folder_path = $7
        WHERE id = $1 AND source_type IN ('radarr', 'sonarr', 'sportarr')
        RETURNING source_type
        "#,
        id as SourceId,
        configuration.url.as_str(),
        api_key.as_ref() as Option<&EncryptedSecret>,
        configuration.quality_profile.id,
        configuration.quality_profile.name,
        configuration.root_folder_path,
        configuration.local_root_folder_path.as_ref() as Option<&AbsoluteFolder>,
    )
    .with_operation("UPDATE", "sources")
    .fetch_optional(db)
    .await
    .context("failed to update the app's Source")?
    .ok_or(UpdateSourceError::NotFound)?;

    Ok(Source::Servarr {
        id,
        app: source_type
            .app()
            .expect("the update only finds apps' Sources"),
        configuration,
    })
}

/// Checks that `app` answers at `url` and takes the API key, then returns the app's quality
/// profiles and root folders. Refuses another app, such as Sonarr at a Radarr Source's URL, and a
/// version older than WatchClub works with.
#[tracing::instrument(skip_all, fields(servarr.app = app.name()))]
pub async fn test_connection(
    http_client: &HttpClient,
    app: ServarrApp,
    url: &str,
    api_key: &SecretString,
) -> Result<ServarrChoices, TestConnectionError> {
    let url: ApiUrl = url.parse()?;
    let client = ServarrClient::new(http_client, app, &url, api_key)?;

    let status = client.fetch_status().await.map_err(report_failed_call)?;
    if status.app_name != app.name() {
        tracing::event!(
            name: "servarr.app.unexpected",
            Level::WARN,
            servarr.app = app.name(),
            exception.message = %format_args!("{} answered, rather than {}", status.app_name, app.name()),
            "another app answered at a Source's URL",
        );
        return Err(TestConnectionError::InvalidUrl);
    }
    let minimum_version = app.minimum_version();
    // A version WatchClub can't read doesn't show that the app is recent enough
    if AppVersion::parse(&status.version).is_none_or(|version| version < minimum_version) {
        return Err(TestConnectionError::UnsupportedVersion {
            version: status.version,
            minimum_version,
        });
    }

    let (quality_profiles, root_folders) =
        tokio::try_join!(client.list_quality_profiles(), client.list_root_folders())
            .map_err(report_failed_call)?;
    Ok(ServarrChoices {
        quality_profiles,
        root_folders,
    })
}

/// Tests the connection to the app of the Radarr, Sonarr or Sportarr Source with this ID, at `url`
/// and with `api_key`, or else with the Source's saved API key, as `test_connection` does.
#[tracing::instrument(skip_all, fields(source.id = %id))]
pub async fn test_saved_connection(
    db: &Pool,
    encryption_key: &EncryptionKey,
    http_client: &HttpClient,
    id: SourceId,
    url: &str,
    api_key: Option<SecretString>,
) -> Result<ServarrChoices, TestSavedConnectionError> {
    let saved = sqlx::query!(
        r#"
        SELECT source_type, api_key_encrypted AS "api_key_encrypted!: EncryptedSecret"
        FROM sources
        WHERE id = $1 AND source_type IN ('radarr', 'sonarr', 'sportarr')
        "#,
        id as SourceId,
    )
    .with_operation("SELECT", "sources")
    .fetch_optional(db)
    .await
    .context("failed to find the app's Source")?
    .ok_or(TestSavedConnectionError::NotFound)?;
    let app = saved
        .source_type
        .app()
        .expect("the query only finds apps' Sources");

    let api_key = match api_key {
        Some(api_key) => api_key,
        None => decrypt_api_key(encryption_key, &saved.api_key_encrypted)?,
    };
    Ok(test_connection(http_client, app, url, &api_key).await?)
}

/// Has the Radarr Source download the Movie in its quality profile and root folder, or keep the one
/// it has, and returns Radarr's ID of it.
#[tracing::instrument(skip_all, fields(source.id = %source_id, content.external_id = %tmdb_id))]
pub async fn request_movie(
    db: &Pool,
    encryption_key: &EncryptionKey,
    http_client: &HttpClient,
    source_id: SourceId,
    tmdb_id: TmdbId,
    title: &str,
) -> anyhow::Result<ServarrItemId> {
    let (api, configuration) = radarr::connect(db, encryption_key, http_client, source_id).await?;
    radarr::find_or_add_movie(&api, &configuration, tmdb_id, title).await
}

/// Returns what the Source's app shows of the downloads of the Content with these IDs, leaving out
/// those it shows nothing of, and has the app refresh their progress for the next check while one
/// downloads. Radarr's Movies, for now.
#[tracing::instrument(skip_all, fields(source.id = %source_id))]
pub async fn check_downloads(
    db: &Pool,
    encryption_key: &EncryptionKey,
    http_client: &HttpClient,
    source_id: SourceId,
    item_ids: &[ServarrItemId],
) -> anyhow::Result<HashMap<ServarrItemId, DownloadState>> {
    let (api, _) = radarr::connect(db, encryption_key, http_client, source_id).await?;
    radarr::download_states(&api, item_ids).await
}

/// Returns whether the candidate's file is a video an import brings in, from its name: an app
/// downloads a Content in whatever format it finds, and lists them all the same.
pub(super) fn holds_a_video(candidate: &ImportCandidate) -> bool {
    Path::new(&candidate.path)
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(tracks::imports_video)
}

/// Returns the client of the API of the Source's app, with the Source's API key, decrypted.
async fn saved_app_api(
    db: &Pool,
    encryption_key: &EncryptionKey,
    http_client: &HttpClient,
    id: SourceId,
    app: ServarrApp,
    url: &ApiUrl,
) -> anyhow::Result<ApiClient> {
    let encrypted = sqlx::query_scalar!(
        r#"
        SELECT api_key_encrypted AS "api_key!: EncryptedSecret"
        FROM sources
        WHERE id = $1 AND source_type = $2
        "#,
        id as SourceId,
        SourceType::from(app) as SourceType,
    )
    .with_operation("SELECT", "sources")
    .fetch_optional(db)
    .await
    .context("failed to find the Source's API key")?
    .context("the Source is gone")?;

    let api_key = encryption_key
        .decrypt(&encrypted)
        .context("failed to decrypt the Source's API key, which has to be entered again")?;
    let credentials =
        ApiCredentials::api_key(&api_key).context("the Source's API key is invalid")?;
    Ok(ApiClient::new(
        http_client,
        url.join(app.api_path()),
        credentials,
    ))
}

/// Returns the saved API key, decrypted to call the app. Refuses it when another key encrypted it,
/// such as before the host changed `ENCRYPTION_KEY`: the Instance Administrator enters it again.
fn decrypt_api_key(
    encryption_key: &EncryptionKey,
    api_key: &EncryptedSecret,
) -> Result<SecretString, TestConnectionError> {
    encryption_key.decrypt(api_key).map_err(|error| {
        tracing::event!(
            name: "sources.api_key.unreadable",
            Level::WARN,
            exception.message = %format_args!("{error:#}"),
            "failed to decrypt a Source's API key",
        );
        TestConnectionError::InvalidApiKey
    })
}

/// Logs why a call to a Source's app failed, which the Instance Administrator doesn't see, and
/// returns the setting the failure shows is wrong: the API key when the app rejects it with a 401,
/// or else the URL.
fn report_failed_call(error: reqwest::Error) -> TestConnectionError {
    let api_key_rejected = error.status() == Some(StatusCode::UNAUTHORIZED);
    // With the causes, such as `connection refused`, which only `anyhow` prints
    let error = anyhow::Error::from(error);
    tracing::event!(
        name: "servarr.call.failed",
        Level::WARN,
        exception.message = %format_args!("{error:#}"),
        "failed to call a Source's app",
    );

    if api_key_rejected {
        TestConnectionError::InvalidApiKey
    } else {
        // Nothing answered, or not as the app's API does, such as a web page, an error or a 404 at
        // the app's API path
        TestConnectionError::InvalidUrl
    }
}

/// Blames the URL when it isn't one WatchClub can call the app's API under, such as `radarr:7878`
/// without `http://`.
impl From<ApiUrlError> for TestConnectionError {
    fn from(_: ApiUrlError) -> Self {
        Self::InvalidUrl
    }
}

/// Blames the API key when it has a character that can't go in a request, such as a line break.
impl From<ApiCredentialsError> for TestConnectionError {
    fn from(_: ApiCredentialsError) -> Self {
        Self::InvalidApiKey
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_first_three_numbers_of_an_apps_version() {
        assert_eq!(
            AppVersion::parse("6.2.1.10461"),
            Some(AppVersion::new(6, 2, 1))
        );
        assert_eq!(AppVersion::parse("5.3"), Some(AppVersion::new(5, 3, 0)));
        assert_eq!(AppVersion::parse("5"), None);
        assert_eq!(AppVersion::parse("develop"), None);
    }

    #[test]
    fn compares_versions_number_by_number() {
        let sonarr_minimum = ServarrApp::Sonarr.minimum_version();

        assert!(AppVersion::parse("4.0.9.2244").unwrap() < sonarr_minimum);
        assert!(AppVersion::parse("4.0.10.2544").unwrap() >= sonarr_minimum);
        assert!(AppVersion::parse("4.1.0").unwrap() > sonarr_minimum);
    }

    #[test]
    fn writes_a_version_without_a_last_0() {
        assert_eq!(ServarrApp::Radarr.minimum_version().to_string(), "5.3");
        assert_eq!(ServarrApp::Sonarr.minimum_version().to_string(), "4.0.10");
    }
}
