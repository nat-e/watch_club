//! `ServarrApp`: the client of a Source's Automation App, which runs every call WatchClub makes to it
//! through the app's own module, so that its callers don't know the apps.

use std::collections::HashMap;

use anyhow::{Context, bail};
use sqlx_otel::QueryAnnotateExt;
use tracing::Level;

use super::{
    DownloadState, ServarrAppKind, ServarrConfiguration, ServarrItemId, chaptarr, radarr, sonarr,
    sportarr,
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

    /// Returns the files the app has for the Content with these app IDs, such as requested Content
    /// it just downloaded, as `list_import_candidates` lists them. Fails for an app that doesn't
    /// download requested Content.
    #[tracing::instrument(skip_all, fields(source.id = %self.source_id, servarr.app = self.kind().name()))]
    pub async fn list_downloaded_content_candidates(
        &self,
        item_ids: &[ServarrItemId],
    ) -> anyhow::Result<Vec<ServarrImportCandidate>> {
        let listed = match &self.configuration {
            ServarrConfiguration::Radarr(common) => {
                radarr::list_movie_candidates(&self.api, common, item_ids).await
            }
            ServarrConfiguration::Chaptarr { common, .. } => {
                chaptarr::list_book_candidates(&self.api, common, item_ids).await
            }
            ServarrConfiguration::Sonarr(_) | ServarrConfiguration::Sportarr(_) => {
                bail!("{} doesn't download requested Content", self.kind().name())
            }
        }?;

        Ok(self.files_an_import_brings_in(listed))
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
    /// a Movie, in the Source's quality profile and root folder, and Chaptarr a Book's ebook, with
    /// its author in the Source's quality profile, root folder and metadata profile. Fails for
    /// Content the app doesn't download, and while Chaptarr prepares the Book's author.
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
    /// it shows nothing of, and has it refresh their progress while one downloads. Fails for an app
    /// that doesn't download requested Content.
    #[tracing::instrument(skip_all, fields(source.id = %self.source_id, servarr.app = self.kind().name()))]
    pub async fn read_download_states(
        &self,
        item_ids: &[ServarrItemId],
    ) -> anyhow::Result<HashMap<ServarrItemId, DownloadState>> {
        match &self.configuration {
            ServarrConfiguration::Radarr(_) => {
                radarr::read_download_states(&self.api, item_ids).await
            }
            ServarrConfiguration::Chaptarr { .. } => {
                chaptarr::read_download_states(&self.api, item_ids).await
            }
            ServarrConfiguration::Sonarr(_) | ServarrConfiguration::Sportarr(_) => {
                bail!("{} doesn't download requested Content", self.kind().name())
            }
        }
    }

    /// Returns which app it is.
    const fn kind(&self) -> ServarrAppKind {
        self.configuration.app_kind()
    }
}
