//! Automation Apps: Radarr, Sonarr, Sportarr and Chaptarr, which a Source can be. This module has
//! their kinds and their Source Configuration, creates and updates their Sources, and tests the
//! connection to an app: that it answers at a URL and takes an API key, with the quality profiles,
//! root folders and metadata profiles the Instance Administrator chooses from.
//!
//! `ServarrApp` runs every call WatchClub makes to a Source's app, through the app's own module:
//! `radarr`, `sonarr`, `sportarr` or `chaptarr`. The apps also download the Content that Content
//! Requests ask for, a `ContentToDownload`: `download_queue` has what they share of their downloads,
//! and `deletions` confirms which Content they no longer have. `client` calls an app to set up a
//! Source.

mod app;
mod chaptarr;
mod client;
mod deletions;
mod download_queue;
mod radarr;
mod sonarr;
mod sportarr;

use std::{
    collections::HashSet,
    fmt::{self, Display, Formatter},
    time::Duration,
};

use anyhow::Context;
use reqwest::StatusCode;
use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use sqlx_otel::QueryAnnotateExt;
use tracing::Level;
use utoipa::ToSchema;

pub use self::app::{RequestedDownloads, ServarrApp, ServarrImportCandidate};
use self::client::ServarrClient;
use super::{Source, SourceId, SourceType, UpdateSourceError};
use crate::{
    AppContext,
    api_client::{ApiCredentialsError, ApiUrl, ApiUrlError, HttpClient},
    changes::{Audience, Change},
    db::Pool,
    domain::contents::{
        ContentType, ExternalContentId, MediaType,
        metadata::{HardcoverId, SportsEventToDownload, TmdbId},
    },
    utils::{
        encryption::{EncryptedSecret, EncryptionKey},
        filesystem::AbsoluteFolder,
    },
};

/// The time an app has to answer with a list as large as its whole library, which the apps don't
/// page: a large one takes over 10 s, the time other calls get
const LIBRARY_TIMEOUT: Duration = Duration::from_secs(60);

/// The most items one call names in its URL, such as the Movies whose files Radarr lists. The URL's
/// first line is limited to 8 KB: 100 IDs take about 1.5 KB
const ITEMS_PER_CALL: usize = 100;

/// One of the Automation Apps that a Source can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ServarrAppKind {
    Radarr,
    Sonarr,
    Sportarr,
    Chaptarr,
}

impl ServarrAppKind {
    /// Returns its name, as it calls itself.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Radarr => "Radarr",
            Self::Sonarr => "Sonarr",
            Self::Sportarr => "Sportarr",
            Self::Chaptarr => "Chaptarr",
        }
    }

    /// Returns the Media Type of the files it downloads.
    pub const fn media_type(self) -> MediaType {
        match self {
            Self::Radarr => MediaType::Movie,
            Self::Sonarr => MediaType::TvShowEpisode,
            Self::Sportarr => MediaType::SportsEvent,
            Self::Chaptarr => MediaType::Ebook,
        }
    }

    /// Returns the segments of its API's path under its URL, such as `api/v3`. Sportarr's own API,
    /// rather than the copy of Sonarr's it also has, which says it's Sonarr. Chaptarr's
    /// Readarr-compatible API for ebooks, which only answers with ebooks, named by their Hardcover
    /// IDs, and gives the authors it adds their ebook settings.
    const fn api_path(self) -> &'static [&'static str] {
        match self {
            Self::Radarr | Self::Sonarr => &["api", "v3"],
            Self::Sportarr => &["api"],
            Self::Chaptarr => &["ebook", "api", "v1"],
        }
    }

    /// Returns its oldest version that WatchClub works with: Radarr lists the files of several
    /// Movies in one call from 5.3, Sonarr lists episodes with their files from 4.0.10, and
    /// Sportarr 4.1.12 and Chaptarr 0.9.1000 are the oldest WatchClub was tested with.
    pub const fn minimum_version(self) -> AppVersion {
        match self {
            Self::Radarr => AppVersion::new(5, 3, 0),
            Self::Sonarr => AppVersion::new(4, 0, 10),
            Self::Sportarr => AppVersion::new(4, 1, 12),
            Self::Chaptarr => AppVersion::new(0, 9, 1000),
        }
    }

    /// Returns the app that downloads requested Content of this type.
    pub const fn downloader_of(content_type: ContentType) -> Self {
        match content_type {
            ContentType::Movie => Self::Radarr,
            ContentType::TvShow => Self::Sonarr,
            ContentType::SportsEvent => Self::Sportarr,
            ContentType::Book => Self::Chaptarr,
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

/// A metadata profile of Chaptarr: which of an author's Books it keeps, such as by language.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct MetadataProfile {
    /// Chaptarr's ID of the profile
    pub id: i32,
    pub name: String,
}

/// What every app's Source Configuration has, without its API key: WatchClub keeps it encrypted,
/// and only decrypts it to call the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommonServarrConfiguration {
    /// The address WatchClub calls the app at, with its API under it
    pub url: ApiUrl,
    /// The quality the app downloads requested Content in
    pub quality_profile: QualityProfile,
    /// The folder the app downloads requested Content to, as the app sees it
    pub root_folder_path: String,
    /// The root folder, as WatchClub sees it when that's another path, such as in Docker
    pub local_root_folder_path: Option<AbsoluteFolder>,
}

impl CommonServarrConfiguration {
    /// Returns the root folder, as WatchClub sees it, which the Source's files' paths are relative
    /// to.
    pub fn local_root_folder(&self) -> &str {
        self.local_root_folder_path
            .as_ref()
            .map_or(self.root_folder_path.as_str(), AbsoluteFolder::as_str)
    }

    /// Returns whether Content that the app downloads to this root folder, in this quality profile,
    /// belongs to the Source. The app's other Content belongs to other Sources.
    fn holds(&self, root_folder_path: Option<&str>, quality_profile_id: Option<i32>) -> bool {
        quality_profile_id == Some(self.quality_profile.id)
            && root_folder_path.is_some_and(|path| self.has_root_folder(path))
    }

    /// Returns whether this path of a root folder, as the app gives it, is the Source's.
    fn has_root_folder(&self, path: &str) -> bool {
        path.trim_end_matches('/') == self.root_folder()
    }

    /// Returns the path of a file, as the app sees it, relative to the Source's root folder, or
    /// None when the app keeps it outside, where WatchClub doesn't look.
    fn relative_path<'a>(&self, path: &'a str) -> Option<&'a str> {
        path.strip_prefix(self.root_folder())?.strip_prefix('/')
    }

    /// Returns the root folder, as the app sees it, without a trailing slash.
    fn root_folder(&self) -> &str {
        self.root_folder_path.trim_end_matches('/')
    }
}

/// The Source Configuration of an app's Source, which says its app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServarrConfiguration {
    Radarr(CommonServarrConfiguration),
    Sonarr(CommonServarrConfiguration),
    Sportarr(CommonServarrConfiguration),
    Chaptarr {
        common: CommonServarrConfiguration,
        /// The metadata profile of the authors Chaptarr adds for requested Books
        metadata_profile: MetadataProfile,
    },
}

impl ServarrConfiguration {
    /// Returns which Automation App the configuration is for.
    pub const fn app_kind(&self) -> ServarrAppKind {
        match self {
            Self::Radarr(_) => ServarrAppKind::Radarr,
            Self::Sonarr(_) => ServarrAppKind::Sonarr,
            Self::Sportarr(_) => ServarrAppKind::Sportarr,
            Self::Chaptarr { .. } => ServarrAppKind::Chaptarr,
        }
    }

    /// Returns what every app's configuration has.
    pub const fn common(&self) -> &CommonServarrConfiguration {
        match self {
            Self::Radarr(common)
            | Self::Sonarr(common)
            | Self::Sportarr(common)
            | Self::Chaptarr { common, .. } => common,
        }
    }

    /// Returns Chaptarr's metadata profile, or None for the apps without.
    const fn metadata_profile(&self) -> Option<&MetadataProfile> {
        match self {
            Self::Chaptarr {
                metadata_profile, ..
            } => Some(metadata_profile),
            Self::Radarr(_) | Self::Sonarr(_) | Self::Sportarr(_) => None,
        }
    }
}

/// The quality profiles, root folders and metadata profiles of an app, which the Instance
/// Administrator chooses a Source's from.
#[derive(Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct ServarrChoices {
    pub quality_profiles: Vec<QualityProfile>,
    /// The paths of its root folders, as it sees them, such as `/movies`
    pub root_folders: Vec<String>,
    /// Chaptarr's ebook metadata profiles, or null for the apps without
    #[schema(required = true)]
    pub metadata_profiles: Option<Vec<MetadataProfile>>,
}

/// A Content for an Automation App to download, with what its app needs to know of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContentToDownload {
    /// Radarr's
    Movie { tmdb_id: TmdbId, title: String },
    /// Sonarr's
    TvShow { tmdb_id: TmdbId },
    /// Sportarr's
    SportsEvent(SportsEventToDownload),
    /// Chaptarr's
    Book { hardcover_id: HardcoverId },
}

impl ContentToDownload {
    /// Returns the External ID of the Content.
    fn external_content_id(&self) -> ExternalContentId {
        match self {
            Self::Movie { tmdb_id, .. } => ExternalContentId::Movie(*tmdb_id),
            Self::TvShow { tmdb_id } => ExternalContentId::TvShow(*tmdb_id),
            Self::SportsEvent(event) => ExternalContentId::SportsEvent(event.id.clone()),
            Self::Book { hardcover_id } => ExternalContentId::Book(*hardcover_id),
        }
    }
}

/// The ID an app gives a Content it downloads, such as Radarr's ID of a Movie, Sonarr's of a
/// series, Sportarr's of a Sports Event or Chaptarr's of a Book.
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
    /// In its download client, with how much is done, from 0 to 100. For a TV Show, the share of
    /// its aired episodes that the app has, or downloads, and for a Sports Event, of its Parts
    Downloading { percent: u8 },
    /// The app has every file it monitors for the Content: for a TV Show, each aired episode but
    /// the specials, and for a Sports Event, the whole event or each Part but the Post Show
    Downloaded,
    /// A download is stuck, and none goes on, such as when it failed or the download client can't
    /// be reached: the Instance Administrator has to look into it
    NeedsAttention,
    /// The app no longer has the Content, such as once the Instance Administrator deleted it there
    Deleted,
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
    /// The app's version is older than its `ServarrAppKind::minimum_version`, or WatchClub can't
    /// read it
    #[error("the app is version {version}, older than {minimum_version}")]
    UnsupportedVersion {
        /// As the app gives it, such as `5.2.6.8376`
        version: String,
        minimum_version: AppVersion,
    },
}

/// The reason the connection to an Automation App Source's app wasn't tested.
#[derive(Debug, thiserror::Error)]
pub enum TestSavedConnectionError {
    /// There's no Automation App Source with the ID
    #[error("no such Automation App Source")]
    NotFound,
    #[error(transparent)]
    Connection(#[from] TestConnectionError),
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// Returns the Content Types that the Instance can download: those whose Automation App has a
/// Source.
#[tracing::instrument(skip_all)]
pub async fn downloadable_content_types(db: &Pool) -> anyhow::Result<HashSet<ContentType>> {
    let connected_source_types = sqlx::query_scalar!("SELECT DISTINCT source_type FROM sources")
        .with_operation("SELECT", "sources")
        .fetch_all(db)
        .await
        .context("failed to list the Source Types that have a Source")?;

    let downloadable = ContentType::ALL.into_iter().filter(|content_type| {
        let app = ServarrAppKind::downloader_of(*content_type);
        connected_source_types.contains(&SourceType::from(app))
    });
    Ok(downloadable.collect())
}

/// Creates a Source of the configuration's app, which keeps the API key encrypted with
/// `encryption_key`, and returns it.
#[tracing::instrument(skip_all, fields(servarr.app = configuration.app_kind().name()))]
pub async fn create(
    context: &AppContext,
    configuration: ServarrConfiguration,
    api_key: &SecretString,
) -> anyhow::Result<Source> {
    let app = configuration.app_kind();
    let common = configuration.common();
    let metadata_profile = configuration.metadata_profile();
    let api_key = context.encryption_key.encrypt(api_key);
    let id = sqlx::query_scalar!(
        r#"
        INSERT INTO sources (
            source_type, media_type, url, api_key_encrypted, quality_profile_id,
            quality_profile_name, root_folder_path, local_root_folder_path, metadata_profile_id,
            metadata_profile_name
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
        RETURNING id
        "#,
        SourceType::from(app) as SourceType,
        app.media_type(),
        common.url.as_str(),
        &api_key as &EncryptedSecret,
        common.quality_profile.id,
        common.quality_profile.name,
        common.root_folder_path,
        common.local_root_folder_path.as_ref() as Option<&AbsoluteFolder>,
        metadata_profile.map(|profile| profile.id),
        metadata_profile.map(|profile| profile.name.as_str()),
    )
    .with_operation("INSERT", "sources")
    .fetch_one(&context.db)
    .await
    .context("failed to create the app's Source")?;

    // Users may now request the type it downloads
    context
        .changes
        .publish(Change::EveryAvailability, Audience::Everyone);
    Ok(Source::Servarr { id, configuration })
}

/// Gives the Source of the configuration's app with this ID the configuration, and the API key
/// encrypted with `encryption_key`, or keeps its saved one without, and returns it.
#[tracing::instrument(skip_all, fields(source.id = %id))]
pub async fn update(
    context: &AppContext,
    id: SourceId,
    configuration: ServarrConfiguration,
    api_key: Option<&SecretString>,
) -> Result<Source, UpdateSourceError> {
    let common = configuration.common();
    let metadata_profile = configuration.metadata_profile();
    let api_key = api_key.map(|api_key| context.encryption_key.encrypt(api_key));
    // Without a new API key, `COALESCE` keeps the one in the row as it is when Postgres writes it,
    // rather than the one the caller read before: a key that another request saved meanwhile stays
    let updated = sqlx::query!(
        r#"
        UPDATE sources
        SET url = $3,
            api_key_encrypted = COALESCE($4, api_key_encrypted),
            quality_profile_id = $5,
            quality_profile_name = $6,
            root_folder_path = $7,
            local_root_folder_path = $8,
            metadata_profile_id = $9,
            metadata_profile_name = $10
        WHERE id = $1 AND source_type = $2
        "#,
        id as SourceId,
        SourceType::from(configuration.app_kind()) as SourceType,
        common.url.as_str(),
        api_key.as_ref() as Option<&EncryptedSecret>,
        common.quality_profile.id,
        common.quality_profile.name,
        common.root_folder_path,
        common.local_root_folder_path.as_ref() as Option<&AbsoluteFolder>,
        metadata_profile.map(|profile| profile.id),
        metadata_profile.map(|profile| profile.name.as_str()),
    )
    .with_operation("UPDATE", "sources")
    .execute(&context.db)
    .await
    .context("failed to update the app's Source")?;

    if updated.rows_affected() == 0 {
        return Err(UpdateSourceError::NotFound);
    }
    Ok(Source::Servarr { id, configuration })
}

/// Checks that `app` answers at `url` and takes the API key, then returns the app's quality
/// profiles and root folders, and Chaptarr's metadata profiles. Refuses another app, such as Sonarr
/// at a Radarr Source's URL, and a version older than WatchClub works with.
#[tracing::instrument(skip_all, fields(servarr.app = app.name()))]
pub async fn test_connection(
    http_client: &HttpClient,
    app: ServarrAppKind,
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

    let metadata_profiles = async {
        match app {
            ServarrAppKind::Chaptarr => client.list_metadata_profiles().await.map(Some),
            ServarrAppKind::Radarr | ServarrAppKind::Sonarr | ServarrAppKind::Sportarr => Ok(None),
        }
    };
    let (quality_profiles, root_folders, metadata_profiles) = tokio::try_join!(
        client.list_quality_profiles(),
        client.list_root_folders(),
        metadata_profiles,
    )
    .map_err(report_failed_call)?;
    Ok(ServarrChoices {
        quality_profiles,
        root_folders,
        metadata_profiles,
    })
}

/// Tests the connection to the app of the Automation App Source with this ID, at `url` and with
/// `api_key`, or else with the Source's saved API key, as `test_connection` does.
#[tracing::instrument(skip_all, fields(source.id = %id))]
pub async fn test_saved_connection(
    context: &AppContext,
    id: SourceId,
    url: &str,
    api_key: Option<SecretString>,
) -> Result<ServarrChoices, TestSavedConnectionError> {
    let saved = sqlx::query!(
        r#"
        SELECT source_type, api_key_encrypted AS "api_key_encrypted!: EncryptedSecret"
        FROM sources
        WHERE id = $1 AND source_type <> 'filesystem'
        "#,
        id as SourceId,
    )
    .with_operation("SELECT", "sources")
    .fetch_optional(&context.db)
    .await
    .context("failed to find the app's Source")?
    .ok_or(TestSavedConnectionError::NotFound)?;
    let app = saved
        .source_type
        .app_kind()
        .expect("the query only finds apps' Sources");

    let api_key = match api_key {
        Some(api_key) => api_key,
        None => decrypt_api_key(&context.encryption_key, &saved.api_key_encrypted)?,
    };
    Ok(test_connection(&context.http_client, app, url, &api_key).await?)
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
        assert_eq!(
            AppVersion::parse("0.9.1000.0"),
            Some(AppVersion::new(0, 9, 1000))
        );
        assert_eq!(AppVersion::parse("5"), None);
        assert_eq!(AppVersion::parse("develop"), None);
    }

    #[test]
    fn compares_versions_number_by_number() {
        let sonarr_minimum = ServarrAppKind::Sonarr.minimum_version();

        assert!(AppVersion::parse("4.0.9.2244").unwrap() < sonarr_minimum);
        assert!(AppVersion::parse("4.0.10.2544").unwrap() >= sonarr_minimum);
        assert!(AppVersion::parse("4.1.0").unwrap() > sonarr_minimum);
    }

    #[test]
    fn writes_a_version_without_a_last_0() {
        assert_eq!(ServarrAppKind::Radarr.minimum_version().to_string(), "5.3");
        assert_eq!(
            ServarrAppKind::Sonarr.minimum_version().to_string(),
            "4.0.10"
        );
    }
}
