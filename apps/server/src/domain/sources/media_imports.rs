//! Media Imports: the runs that bring the files of a Source into WatchClub as Media Files,
//! matched to their Movie's Part, with their Subtitle Files.
//!
//! An import is queued, then a job runs it. It lists what the Source has, from Radarr or from its
//! folder, asks the disk what changed since the last import, matches the new and changed videos to
//! their Movie, and saves them. Only the files that changed are processed again, so an import
//! every 15 minutes costs little once a Library is in.

pub(super) mod disk;
mod store;

use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

use anyhow::Context;
use tracing::Level;

use self::{
    disk::{FileStamp, FolderScan, SubtitleFile},
    store::{FileToSave, MatchUpdate, RemovedCounts, SavedCounts, SavedFile},
};
use super::{Source, SourceId, filesystem, servarr::radarr};
use crate::{
    api_client::HttpClient,
    db::Pool,
    domain::{
        contents::{
            matching::{self, MovieIdentity},
            metadata::MetadataProviders,
        },
        sources::{self, jobs::ImportMediaFiles},
    },
    jobs,
    utils::encryption::EncryptionKey,
};

/// The number of files an import matches and saves at a time: large enough that a Library of
/// thousands of files takes few transactions, small enough that each is short
const BATCH_SIZE: usize = 500;

/// The number of paths a log event names, so that one unreadable folder doesn't fill the logs
const EXAMPLE_PATHS: usize = 10;

/// Which files of its Source a Media Import processes: those not imported yet and those that
/// changed since, or all of them.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ImportScope {
    NewAndChanged,
    All,
}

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

/// A file that a Source lists, which an import saves as a Media File, with what the Source says of
/// its Movie.
#[derive(Debug)]
pub(in crate::domain::sources) struct ImportCandidate {
    /// Relative to the Source's folder, so that moving the folder keeps its Media Files
    pub path: String,
    pub identity: MovieIdentity,
}

/// What an import found to save, and what the Source no longer lists.
#[derive(Debug, Default)]
struct ChangedFiles {
    /// The candidates to save, with whether each needs matching again
    to_save: Vec<CandidateToSave>,
    /// The paths of the Source's Media Files that it no longer lists
    no_longer_listed: Vec<String>,
}

/// An import candidate to save as a Media File, with what the disk says of it.
#[derive(Debug)]
struct CandidateToSave {
    candidate: ImportCandidate,
    stamp: FileStamp,
    subtitle_files: Vec<SubtitleFile>,
    /// Whether its video is new or changed, so its Movie has to be found again
    needs_matching: bool,
}

/// What an import did, which it logs when it ends.
#[derive(Clone, Copy, Debug, Default)]
struct ImportedCounts {
    matched: u64,
    unmatched: u64,
    /// The files whose matching failed, such as when TMDB answered with an error
    failed: u64,
    saved: SavedCounts,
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
    // A Source keeps its Source Type and Media Type, so what it can do doesn't change under the
    // import. Only a Source deleted right here slips through, and its UPDATE then saves nothing
    let source = sources::get(db, source_id)
        .await?
        .ok_or(QueueImportError::NotFound)?;
    if !source.can_import() {
        return Err(QueueImportError::NotFound);
    }

    let mut transaction = db
        .begin()
        .await
        .context("failed to start a transaction")
        .map_err(QueueImportError::Internal)?;
    if !store::set_import_queued(&mut transaction, source_id).await? {
        return Err(QueueImportError::AlreadyImporting);
    }
    jobs::enqueue(&mut transaction, ImportMediaFiles { source_id, scope })
        .await
        .context("failed to queue the import")?;

    transaction
        .commit()
        .await
        .context("failed to queue the import")?;
    Ok(())
}

/// Imports the Source's files: lists them, removes those gone, matches the new and changed ones,
/// or all of them, to their Movie, and saves them with their Subtitle Files.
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

    let result = import_files(
        db,
        metadata_providers,
        encryption_key,
        http_client,
        &source,
        scope,
    )
    .await;
    store::set_import_finished(db, source_id).await?;
    result
}

/// Imports the Source's files, between `run`'s checks and the time it saves that the import
/// finished.
async fn import_files(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    encryption_key: &EncryptionKey,
    http_client: &HttpClient,
    source: &Source,
    scope: ImportScope,
) -> anyhow::Result<()> {
    let source_id = source.id();
    let folder = Path::new(import_folder(source));

    // An unmounted disk, or a folder WatchClub lost its rights on, says nothing about the
    // Source's files: the import stops rather than take them all for gone
    if !disk::can_read_folder(folder).await {
        anyhow::bail!("the Source's folder isn't a folder WatchClub can read");
    }

    let candidates = list_import_candidates(db, encryption_key, http_client, source).await?;
    let listed_count = candidates.len();

    let folder_scan = disk::scan_folders(folder, candidates).await?;
    let missing_count = folder_scan.missing.len();
    let unreadable_count = folder_scan.unreadable.len();
    report_files_not_read(&folder_scan);
    let saved_files = store::list_saved_files(db, source_id).await?;
    let changed = compare_with_saved_files(folder_scan, &saved_files, scope);

    let removed =
        remove_files_that_are_gone(db, source_id, folder, changed.no_longer_listed).await?;
    let counts =
        match_and_save_candidates(db, metadata_providers, source_id, changed.to_save).await?;

    tracing::event!(
        name: "sources.import.finished",
        Level::INFO,
        import.listed = listed_count,
        import.matched = counts.matched,
        import.unmatched = counts.unmatched,
        import.failed = counts.failed,
        import.missing = missing_count,
        import.unreadable = unreadable_count,
        import.removed = removed.media_files,
        import.subtitle_files_saved = counts.saved.subtitle_files_saved,
        import.subtitle_files_removed =
            counts.saved.subtitle_files_removed + removed.subtitle_files,
        "imported the Source's files",
    );
    Ok(())
}

/// Returns the folder the Source's paths are relative to: a Filesystem Source's folder, or the
/// root folder of a Radarr Source's app, as WatchClub sees it.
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

/// Returns the import candidates the Source lists, from Radarr or its folder.
async fn list_import_candidates(
    db: &Pool,
    encryption_key: &EncryptionKey,
    http_client: &HttpClient,
    source: &Source,
) -> anyhow::Result<Vec<ImportCandidate>> {
    match source {
        Source::Filesystem { path, .. } => {
            filesystem::list_import_candidates(Path::new(path.as_str())).await
        }
        Source::Servarr {
            id, configuration, ..
        } => {
            radarr::list_import_candidates(db, encryption_key, http_client, *id, configuration)
                .await
        }
    }
}

/// Returns the candidates to save, with whether each needs matching, and the saved Media Files the
/// Source no longer lists.
///
/// A candidate needs saving when it's new, when its own size or times changed, when its Subtitle
/// Files changed, or when the scope is All. It needs matching again only when the video itself is
/// new or changed, so that a subtitle file added next to it doesn't call TMDB.
fn compare_with_saved_files(
    folder_scan: FolderScan,
    saved_files: &HashMap<String, SavedFile>,
    scope: ImportScope,
) -> ChangedFiles {
    let imports_everything = scope == ImportScope::All;
    let listed_paths: HashSet<&str> = folder_scan
        .on_disk
        .iter()
        .map(|found| found.candidate.path.as_str())
        .chain(folder_scan.missing.iter().map(String::as_str))
        .chain(folder_scan.unreadable.iter().map(String::as_str))
        .collect();

    // A Source that lists no file at all, such as an unmounted disk or a Radarr that lost its
    // library, removes none of its Media Files
    let no_longer_listed = if listed_paths.is_empty() {
        Vec::new()
    } else {
        saved_files
            .keys()
            .filter(|path| !listed_paths.contains(path.as_str()))
            .cloned()
            .collect()
    };

    let mut to_save = Vec::new();
    for found in folder_scan.on_disk {
        let saved = saved_files.get(&found.candidate.path);
        let needs_matching =
            imports_everything || saved.is_none_or(|saved| saved.stamp != found.stamp);
        let subtitle_files_changed =
            saved.is_none_or(|saved| saved.subtitle_files != stamps_by_path(&found.subtitle_files));

        if needs_matching || subtitle_files_changed {
            to_save.push(CandidateToSave {
                candidate: found.candidate,
                stamp: found.stamp,
                subtitle_files: found.subtitle_files,
                needs_matching,
            });
        }
    }

    ChangedFiles {
        to_save,
        no_longer_listed,
    }
}

/// Returns the `FileStamp` of each subtitle file by path, as the saved ones are.
fn stamps_by_path(subtitle_files: &[SubtitleFile]) -> HashMap<String, FileStamp> {
    subtitle_files
        .iter()
        .map(|subtitle_file| (subtitle_file.path.clone(), subtitle_file.stamp))
        .collect()
}

/// Deletes the Media Files the Source no longer lists and that are gone from disk, with their
/// Subtitle Files, and returns how many of each went. A file WatchClub can't look at stays, so
/// that a folder it can't read keeps its Media Files.
async fn remove_files_that_are_gone(
    db: &Pool,
    source_id: SourceId,
    folder: &Path,
    no_longer_listed: Vec<String>,
) -> anyhow::Result<RemovedCounts> {
    if no_longer_listed.is_empty() {
        return Ok(RemovedCounts::default());
    }

    let gone = disk::find_missing_files(folder, no_longer_listed).await?;
    if gone.is_empty() {
        return Ok(RemovedCounts::default());
    }
    store::delete_media_files(db, source_id, &gone).await
}

/// Saves the candidates as Media Files with their Subtitle Files, in batches of 500, after
/// matching to their Movie those that need it.
///
/// A candidate whose matching fails isn't saved: a new one stays out, and a changed one keeps its
/// match, size and times, so the next import tries it again.
async fn match_and_save_candidates(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    source_id: SourceId,
    mut candidates: Vec<CandidateToSave>,
) -> anyhow::Result<ImportedCounts> {
    candidates.sort_by(|one, other| one.candidate.path.cmp(&other.candidate.path));

    let mut counts = ImportedCounts::default();
    for batch in candidates.chunks_mut(BATCH_SIZE) {
        let mut files = Vec::with_capacity(batch.len());
        for candidate in batch.iter_mut() {
            let Some(match_update) =
                match_candidate(db, metadata_providers, candidate, &mut counts).await
            else {
                continue;
            };
            files.push(FileToSave {
                path: std::mem::take(&mut candidate.candidate.path),
                stamp: candidate.stamp,
                subtitle_files: std::mem::take(&mut candidate.subtitle_files),
                match_update,
            });
        }

        counts
            .saved
            .add(store::save_media_files(db, source_id, &files).await?);
    }

    Ok(counts)
}

/// Returns what saving the candidate does to the Parts it holds, or None when its matching failed,
/// which leaves it as it is until the next import.
async fn match_candidate(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    candidate: &CandidateToSave,
    counts: &mut ImportedCounts,
) -> Option<MatchUpdate> {
    if !candidate.needs_matching {
        return Some(MatchUpdate::Keep);
    }

    match matching::match_movie(db, metadata_providers, &candidate.candidate.identity).await {
        Ok(Some(media_id)) => {
            counts.matched += 1;
            Some(MatchUpdate::Matched(media_id))
        }
        Ok(None) => {
            counts.unmatched += 1;
            Some(MatchUpdate::Unmatched)
        }
        Err(error) => {
            counts.failed += 1;
            tracing::event!(
                name: "sources.import.match_failed",
                Level::WARN,
                file.path = %candidate.candidate.path,
                exception.message = %format_args!("{error:#}"),
                "failed to find the Movie of a file, which the next import tries again",
            );
            None
        }
    }
}

/// Logs the files the Source lists that WatchClub couldn't look at, with a few of their paths
/// rather than one event per file.
fn report_files_not_read(folder_scan: &FolderScan) {
    if !folder_scan.missing.is_empty() {
        tracing::event!(
            name: "sources.import.files_missing",
            Level::WARN,
            import.missing = folder_scan.missing.len(),
            file.paths = %examples(&folder_scan.missing),
            "skipped the files the Source lists that aren't on disk",
        );
    }
    if !folder_scan.unreadable.is_empty() {
        tracing::event!(
            name: "sources.import.folders_unreadable",
            Level::WARN,
            import.unreadable = folder_scan.unreadable.len(),
            file.paths = %examples(&folder_scan.unreadable),
            "skipped the files of the Source in a folder WatchClub can't read",
        );
    }
}

/// Returns up to ten of the paths, as one line.
fn examples(paths: &[String]) -> String {
    paths
        .iter()
        .take(EXAMPLE_PATHS)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}
