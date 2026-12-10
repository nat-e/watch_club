//! Media Imports: the runs that bring the files of a Source into the Library, one at a time per
//! Source.
//!
//! An import is queued, then a job runs it. It lists what the Source has, from its Automation App
//! or its folder, and has the Library bring the files in: `library::media_files::import` reads the
//! new and changed ones, matches the new ones to the Media they hold, and saves them.
//!
//! `import_downloaded_files` brings in some files of a Source's app, such as a requested Book that
//! Chaptarr just downloaded, at once: it doesn't wait for the Source's import, nor stop one from
//! running. Both give a file of the Content a Source Request names that Content's External ID,
//! which matching tries first: Chaptarr can name a requested Book by another Hardcover ID than the
//! one WatchClub asked with.

mod store;

use std::path::Path;

use anyhow::Context;
use tracing::Level;

use super::{
    Source, SourceId, filesystem,
    servarr::{ServarrApp, ServarrImportCandidate},
};
use crate::{
    api_client::HttpClient,
    db::Pool,
    domain::{
        contents::metadata::MetadataProviders,
        library::media_files::{self, ImportCandidate, ImportScope},
        requests,
        sources::{self, jobs::ImportMediaFiles},
    },
    jobs,
    utils::encryption::EncryptionKey,
};

/// The reason an import wasn't queued.
#[derive(Debug, thiserror::Error)]
pub enum QueueImportError {
    #[error("no Source has this ID")]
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
    let Some(is_importing) = store::lock_source_for_import(&mut transaction, source_id).await?
    else {
        return Err(QueueImportError::NotFound);
    };
    if is_importing {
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

/// Imports the Source's files: lists them, and has the Library bring them in. A file of the Content
/// a Source Request names gets that Content's External ID.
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

        let candidates = match &source {
            Source::Filesystem {
                path, media_type, ..
            } => filesystem::list_import_candidates(Path::new(path.as_str()), *media_type).await?,
            Source::Servarr { .. } => {
                let servarr_app =
                    ServarrApp::connect(db, encryption_key, http_client, source_id).await?;
                let candidates = servarr_app.list_import_candidates().await?;
                identify_requested(db, source_id, candidates).await?
            }
        };
        let listed_count = candidates.len();
        let counts =
            media_files::import(db, metadata_providers, folder, source_id, scope, candidates)
                .await?;

        tracing::event!(
            name: "sources.import.finished",
            Level::INFO,
            import.listed = listed_count,
            import.saved = counts.saved,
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

/// Brings in these files of the Source's app, such as those of requested Content it downloaded,
/// without waiting for a Media Import of the Source. Only the new and changed ones are read, so
/// bringing in the same files again costs little.
///
/// It leaves the Source's other Media Files alone, so it can run beside a Media Import of the
/// Source, whose saves take turns with its own.
#[tracing::instrument(skip_all, fields(source.id = %servarr_app.source_id(), import.listed = candidates.len()))]
pub async fn import_downloaded_files(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    servarr_app: &ServarrApp,
    candidates: Vec<ServarrImportCandidate>,
) -> anyhow::Result<()> {
    if candidates.is_empty() {
        return Ok(());
    }

    let source_id = servarr_app.source_id();
    let candidates = identify_requested(db, source_id, candidates).await?;
    let listed_count = candidates.len();
    let folder = Path::new(servarr_app.configuration().common().local_root_folder());
    let counts =
        media_files::import_some(db, metadata_providers, folder, source_id, candidates).await?;

    // A TV Show's files come in again at every check until it's downloaded: only an import that
    // saved one says so
    if counts.saved == 0 {
        return Ok(());
    }
    tracing::event!(
        name: "sources.content_import.finished",
        Level::INFO,
        import.listed = listed_count,
        import.saved = counts.saved,
        import.matched = counts.matched,
        import.unmatched = counts.unmatched,
        import.skipped = counts.skipped,
        import.subtitle_files_read = counts.subtitle_files_read,
        import.subtitle_files_skipped = counts.subtitle_files_skipped,
        import.subtitle_files_removed = counts.subtitle_files_removed,
        "imported the files of some Contents of the Source",
    );
    Ok(())
}

/// Returns the app's candidates as the Library imports them, with the External ID of the Content
/// that the Source's Source Request for its item names, when there's one.
async fn identify_requested(
    db: &Pool,
    source_id: SourceId,
    candidates: Vec<ServarrImportCandidate>,
) -> anyhow::Result<Vec<ImportCandidate>> {
    let requested = requests::requested_contents(db, source_id).await?;
    Ok(candidates
        .into_iter()
        .map(
            |ServarrImportCandidate {
                 item_id,
                 mut candidate,
             }| {
                if let Some(content) = requested.get(&item_id) {
                    candidate.identity.set_external_id(content.clone());
                }
                candidate
            },
        )
        .collect())
}

/// Returns whether the Source's folder is a folder WatchClub can read, which an import needs before
/// it decides that a file is gone.
async fn can_read_folder(folder: &Path) -> bool {
    tokio::fs::read_dir(folder).await.is_ok()
}

/// Returns the folder the Source's paths are relative to: a Filesystem Source's folder, or the
/// root folder of an Automation App Source's app, as WatchClub sees it.
fn import_folder(source: &Source) -> &str {
    match source {
        Source::Filesystem { path, .. } => path.as_str(),
        Source::Servarr { configuration, .. } => configuration.common().local_root_folder(),
    }
}
