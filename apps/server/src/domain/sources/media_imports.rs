//! Media Imports: the runs that bring the files of a Source into the Library, one at a time per
//! Source.
//!
//! An import is queued, then a job runs it. It lists what the Source has, from Radarr, Sonarr,
//! Sportarr or its folder, and has the Library bring the files in: `library::media_files::import` reads the new and
//! changed ones, matches the new ones to the Media they hold, and saves them.

mod store;

use std::path::Path;

use anyhow::Context;
use tracing::Level;

use super::{
    Source, SourceId, filesystem,
    servarr::{ServarrApp, radarr, sonarr, sportarr},
};
use crate::{
    api_client::HttpClient,
    db::Pool,
    domain::{
        contents::metadata::MetadataProviders,
        library::media_files::{self, ImportCandidate, ImportScope},
        sources::{self, jobs::ImportMediaFiles},
    },
    jobs,
    utils::encryption::EncryptionKey,
};

/// The reason an import wasn't queued.
#[derive(Debug, thiserror::Error)]
pub enum QueueImportError {
    /// There's no Source with the ID, or it can't import its files yet
    #[error("no Source that imports has this ID")]
    NotFound,
    #[error("an import for the Source waits or runs")]
    AlreadyImporting,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// Queues an import for the Source, of the files in the scope, unless one for it waits or runs.
///
/// The Source's row holds when its last import was queued and finished, so that two imports of one
/// Source never run at once, whoever asks for them.
#[tracing::instrument(skip_all, fields(source.id = %source_id, import.scope = ?scope))]
pub async fn queue(
    db: &Pool,
    source_id: SourceId,
    scope: ImportScope,
) -> Result<(), QueueImportError> {
    let mut transaction = db.begin().await.context("failed to start a transaction")?;

    // Reading the Source in the transaction that queues the import locks it: a Source deleted,
    // or an import queued, right here waits for this one to commit
    let Some(locked) = store::lock_source_for_import(&mut transaction, source_id).await? else {
        return Err(QueueImportError::NotFound);
    };
    if !locked.source.can_import() {
        return Err(QueueImportError::NotFound);
    }
    if locked.is_importing {
        return Err(QueueImportError::AlreadyImporting);
    }

    store::set_import_queued(&mut transaction, source_id).await?;
    jobs::enqueue(&mut transaction, ImportMediaFiles { source_id, scope })
        .await
        .context("failed to queue the import")?;

    transaction
        .commit()
        .await
        .context("failed to queue the import")?;
    Ok(())
}

/// Imports the Source's files: lists them, and has the Library bring them in.
///
/// It ends by saving that the import finished, even when listing the Source's files failed, so
/// that a Radarr that doesn't answer doesn't leave the Source importing for an hour.
#[tracing::instrument(skip_all, fields(source.id = %source_id, import.scope = ?scope))]
pub async fn run(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    encryption_key: &EncryptionKey,
    http_client: &HttpClient,
    source_id: SourceId,
    scope: ImportScope,
) -> anyhow::Result<()> {
    // Nothing to import: the Source was deleted while the import waited
    let Some(source) = sources::get(db, source_id).await? else {
        return Ok(());
    };

    let imported: anyhow::Result<()> = async {
        let folder = Path::new(import_folder(&source));

        // An unmounted disk, or a folder WatchClub lost its rights on, says nothing of the
        // Source's files: the import stops rather than take them all for gone
        if !can_read_folder(folder).await {
            anyhow::bail!("the Source's folder isn't a folder WatchClub can read");
        }

        let candidates = list_import_candidates(db, encryption_key, http_client, &source).await?;
        let listed_count = candidates.len();
        let counts =
            media_files::import(db, metadata_providers, folder, source_id, scope, candidates)
                .await?;

        tracing::event!(
            name: "sources.import.finished",
            Level::INFO,
            import.listed = listed_count,
            import.read = counts.read,
            import.matched = counts.matched,
            import.unmatched = counts.unmatched,
            import.skipped = counts.skipped,
            import.removed = counts.media_files_removed,
            import.subtitle_files_read = counts.subtitle_files_read,
            import.subtitle_files_skipped = counts.subtitle_files_skipped,
            import.subtitle_files_removed = counts.subtitle_files_removed,
            "imported the Source's files",
        );
        Ok(())
    }
    .await;

    // Always save that the import finished, whatever it did: a Radarr that doesn't answer mustn't
    // leave the Source importing for an hour
    store::set_import_finished(db, source_id).await?;
    imported
}

/// Returns whether the Source's folder is a folder WatchClub can read, which an import needs before
/// it decides that a file is gone.
async fn can_read_folder(folder: &Path) -> bool {
    tokio::fs::read_dir(folder).await.is_ok()
}

/// Returns the folder the Source's paths are relative to: a Filesystem Source's folder, or the
/// root folder of a Radarr, Sonarr or Sportarr Source's app, as WatchClub sees it.
fn import_folder(source: &Source) -> &str {
    match source {
        Source::Filesystem { path, .. } => path.as_str(),
        Source::Servarr { configuration, .. } => configuration
            .local_root_folder_path
            .as_ref()
            .map_or(configuration.root_folder_path.as_str(), |folder| {
                folder.as_str()
            }),
    }
}

/// Returns the import candidates the Source lists, from Radarr, Sonarr, Sportarr or its folder.
async fn list_import_candidates(
    db: &Pool,
    encryption_key: &EncryptionKey,
    http_client: &HttpClient,
    source: &Source,
) -> anyhow::Result<Vec<ImportCandidate>> {
    match source {
        Source::Filesystem {
            path, media_type, ..
        } => filesystem::list_import_candidates(Path::new(path.as_str()), *media_type).await,
        Source::Servarr {
            id,
            app: ServarrApp::Radarr,
            configuration,
        } => {
            radarr::list_import_candidates(db, encryption_key, http_client, *id, configuration)
                .await
        }
        Source::Servarr {
            id,
            app: ServarrApp::Sonarr,
            configuration,
        } => {
            sonarr::list_import_candidates(db, encryption_key, http_client, *id, configuration)
                .await
        }
        Source::Servarr {
            id,
            app: ServarrApp::Sportarr,
            configuration,
        } => {
            sportarr::list_import_candidates(db, encryption_key, http_client, *id, configuration)
                .await
        }
    }
}
