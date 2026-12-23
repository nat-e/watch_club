//! `ServarrApp`: the client of a Source's Automation App, which runs every call WatchClub makes to it
//! through the app's own module, so that its callers don't know the apps.

use std::collections::HashMap;

use anyhow::{Context, bail};
use serde::de::IgnoredAny;
use sqlx_otel::QueryAnnotateExt;
use tracing::Level;

use super::{
    DownloadState, ServarrAppKind, ServarrConfiguration, ServarrItemId, chaptarr,
    client::SystemStatus, radarr, sonarr, sportarr,
};
use crate::{
    api_client::{ApiClient, ApiCredentials, HttpClient},
    db::Pool,
    domain::{
        contents::ExternalContentId,
        library::media_files::{self, ImportCandidate},
        sources::{self, Source, SourceId},
    },
    utils::{
        encryption::{EncryptedSecret, EncryptionKey},
        filesystem::file_name,
    },
};

/// The Automation App of a Source, with its Source Configuration and its API key, decrypted, which
/// runs every call WatchClub makes to it.
#[derive(Debug)]
pub struct ServarrApp {
    source_id: SourceId,
    configuration: ServarrConfiguration,
    /// The client of the app's API, which calls it with the Source's API key
    api: ApiClient,
}

/// A file that a Source's app lists, with the app's ID of the Content it holds: Radarr's Movie,
/// Sonarr's series, Sportarr's Sports Event or Chaptarr's Book.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServarrImportCandidate {
    pub item_id: ServarrItemId,
    pub candidate: ImportCandidate,
}

/// What an app shows of the Content WatchClub asked it for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestedDownloads {
    /// The Download State of each Content it shows one of, by the app's ID of it
    pub states: HashMap<ServarrItemId, DownloadState>,
    /// The files it has of the Content: a Downloaded Movie's or Book's, a TV Show's episodes
    pub candidates: Vec<ServarrImportCandidate>,
}

impl ServarrApp {
    /// Returns the app of the Automation App Source with this ID, from its configuration and API
    /// key, which it reads at once. Fails when there's no such Source, or when another key
    /// encrypted its API key, such as before the host changed `ENCRYPTION_KEY`.
    pub async fn connect(
        db: &Pool,
        encryption_key: &EncryptionKey,
        http_client: &HttpClient,
        source_id: SourceId,
    ) -> anyhow::Result<Self> {
        let Some(Source::Servarr { configuration, .. }) = sources::get(db, source_id).await? else {
            bail!("there's no Automation App Source with this ID");
        };
        let encrypted = sqlx::query_scalar!(
            r#"SELECT api_key_encrypted AS "api_key!: EncryptedSecret" FROM sources WHERE id = $1"#,
            source_id as SourceId,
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
        let api_url = configuration
            .common()
            .url
            .join(configuration.app_kind().api_path());
        Ok(Self {
            source_id,
            api: ApiClient::new(http_client, api_url, credentials),
            configuration,
        })
    }

    /// Returns the ID of the app's Source.
    pub const fn source_id(&self) -> SourceId {
        self.source_id
    }

    /// Returns the Source's configuration.
    pub const fn configuration(&self) -> &ServarrConfiguration {
        &self.configuration
    }

    /// Returns the files the app has for the Source as import candidates, with their paths
    /// relative to its root folder, leaving out those an import doesn't bring in.
    #[tracing::instrument(skip_all, fields(source.id = %self.source_id, servarr.app = self.kind().name()))]
    pub async fn list_import_candidates(&self) -> anyhow::Result<Vec<ServarrImportCandidate>> {
        let listed = match &self.configuration {
            ServarrConfiguration::Radarr(common) => {
                radarr::list_import_candidates(&self.api, common).await
            }
            ServarrConfiguration::Sonarr(common) => {
                sonarr::list_import_candidates(&self.api, common).await
            }
            ServarrConfiguration::Sportarr(common) => {
                sportarr::list_import_candidates(&self.api, common).await
            }
            ServarrConfiguration::Chaptarr { common, .. } => {
                chaptarr::list_import_candidates(&self.api, common).await
            }
        }?;

        let candidates = self.files_an_import_brings_in(listed);
        tracing::event!(
            name: "sources.servarr.listed",
            Level::INFO,
            import.candidates = candidates.len(),
            "listed the files of the Source's app",
        );
        Ok(candidates)
    }

    /// Returns the candidates whose file an import brings in, which the Library decides from its
    /// name: an app downloads a Content in whatever format it finds, and lists them all the same.
    fn files_an_import_brings_in(
        &self,
        candidates: Vec<ServarrImportCandidate>,
    ) -> Vec<ServarrImportCandidate> {
        let media_type = self.kind().media_type();
        candidates
            .into_iter()
            .filter(|listed| {
                media_files::imports_file(media_type, file_name(&listed.candidate.path))
            })
            .collect()
    }

    /// Has the app download the Content, or keep the one it has, and returns its ID of it: Radarr
    /// a Movie, in the Source's quality profile and root folder, Sonarr a whole TV Show, in the
    /// same way, and Chaptarr a Book's ebook, with its author in the Source's quality profile, root
    /// folder and metadata profile. Fails for Content the app doesn't download or doesn't know,
    /// and while Chaptarr prepares the Book's author.
    #[tracing::instrument(skip_all, fields(
        source.id = %self.source_id,
        servarr.app = self.kind().name(),
        content.external_id = content.external_id(),
    ))]
    pub async fn request_download(
        &self,
        content: &ExternalContentId,
        title: &str,
    ) -> anyhow::Result<ServarrItemId> {
        match (&self.configuration, content) {
            (ServarrConfiguration::Radarr(common), ExternalContentId::Movie(tmdb_id)) => {
                radarr::find_or_add_movie(&self.api, common, *tmdb_id, title).await
            }
            (ServarrConfiguration::Sonarr(common), ExternalContentId::TvShow(tmdb_id)) => {
                sonarr::find_or_add_series(&self.api, common, *tmdb_id).await
            }
            (
                ServarrConfiguration::Chaptarr {
                    common,
                    metadata_profile,
                },
                ExternalContentId::Book(hardcover_id),
            ) => {
                chaptarr::find_or_add_book(&self.api, common, metadata_profile, *hardcover_id).await
            }
            _ => bail!(
                "{} doesn't download {:?} Content",
                self.kind().name(),
                content.content_type()
            ),
        }
    }

    /// Returns what the app shows of the downloads of the Content with these IDs, leaving out those
    /// it shows nothing of, with the files it has of them, as `list_import_candidates` lists them,
    /// and has it refresh their progress while one downloads. Content is only Deleted once the app
    /// said twice that it doesn't have it. Fails for an app that doesn't download requested Content.
    #[tracing::instrument(skip_all, fields(source.id = %self.source_id, servarr.app = self.kind().name()))]
    pub async fn check_downloads(
        &self,
        item_ids: &[ServarrItemId],
    ) -> anyhow::Result<RequestedDownloads> {
        let (item_route, downloads) = match &self.configuration {
            ServarrConfiguration::Radarr(common) => (
                "/movie/{id}",
                radarr::check_downloads(&self.api, common, item_ids).await?,
            ),
            ServarrConfiguration::Sonarr(common) => (
                "/series/{id}",
                sonarr::check_downloads(&self.api, common, item_ids).await?,
            ),
            ServarrConfiguration::Chaptarr { common, .. } => (
                "/book/{id}",
                chaptarr::check_downloads(&self.api, common, item_ids).await?,
            ),
            ServarrConfiguration::Sportarr(_) => {
                bail!("{} doesn't download requested Content", self.kind().name())
            }
        };

        Ok(RequestedDownloads {
            states: self.confirm_deletions(item_route, downloads.states).await?,
            candidates: self.files_an_import_brings_in(downloads.candidates),
        })
    }

    /// Returns the Download States without the Deleted ones of the Content the app has after all,
    /// which it reads again at `item_route`. Fails when the app itself doesn't answer: a reverse
    /// proxy can answer 404 to every call while the app restarts, and WatchClub never undoes a
    /// deletion.
    async fn confirm_deletions(
        &self,
        item_route: &'static str,
        mut states: HashMap<ServarrItemId, DownloadState>,
    ) -> anyhow::Result<HashMap<ServarrItemId, DownloadState>> {
        let deleted_item_ids: Vec<ServarrItemId> = states
            .iter()
            .filter(|(_, state)| **state == DownloadState::Deleted)
            .map(|(item_id, _)| *item_id)
            .collect();
        if deleted_item_ids.is_empty() {
            return Ok(states);
        }

        let app_name = self.kind().name();
        let answering_app: SystemStatus =
            self.api
                .get_required("/system/status", &[], &[])
                .await
                .with_context(|| format!("failed to check that {app_name} runs"))?;
        if answering_app.app_name != app_name {
            bail!(
                "{} answered, rather than {app_name}",
                answering_app.app_name
            );
        }

        for item_id in deleted_item_ids {
            let item: Option<IgnoredAny> = self
                .api
                .get(item_route, &[&item_id.to_string()], &[])
                .await
                .with_context(|| format!("failed to check that {app_name} deleted a Content"))?;
            if item.is_some() {
                states.remove(&item_id);
            }
        }
        Ok(states)
    }

    /// Returns which app it is.
    const fn kind(&self) -> ServarrAppKind {
        self.configuration.app_kind()
    }
}
