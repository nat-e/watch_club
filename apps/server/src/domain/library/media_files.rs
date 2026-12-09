//! Media Files: the files that Sources bring, with their tracks, the Parts of Media they hold and
//! their Subtitle Files, which a Media Import keeps up to date.
//!
//! A Media Import lists its Source's files, then has `import` bring them in. `import` checks each
//! video and its subtitle files on disk, against what the last import saved: it reads the new and
//! changed ones with ffprobe, matches the new videos to the Media they hold, and saves them, 20 at
//! a time.
//! Only what changed is read again, so an import every 15 minutes costs little once a Library is
//! in. `import_some` brings in a few of a Source's files the same way, such as a requested Movie's
//! that Radarr just downloaded.
//!
//! Imports of one Source can run at once, such as a Media Import and a requested Movie's. Their
//! saves take turns and go by path, so they keep one Media File per path: at worst, both read the
//! same file.

mod disk;
mod store;

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::Path,
};

use tracing::Level;

use self::store::{
    MediaFileToSave, RemovedCounts, SavedMediaFile, SubtitleFileToSave, VideoUpdate,
};
use super::tracks;
use crate::{
    db::Pool,
    domain::{
        contents::{
            matching::{self, MediaIdentity},
            metadata::MetadataProviders,
        },
        sources::SourceId,
    },
};

/// The number of files an import reads and matches before it saves them, in one transaction: an
/// import that stops, such as when its job's hour runs out, loses at most this many reads
const BATCH_SIZE: usize = 20;

/// A file that a Source lists, which an import saves as a Media File, with what the Source says of
/// its Media.
#[derive(Debug)]
pub struct ImportCandidate {
    /// Relative to the Source's folder, so that moving the folder keeps its Media Files
    pub path: String,
    pub identity: MediaIdentity,
}

/// Which videos of its Source a Media Import reads: those not imported yet and those that changed
/// since, or all of them. Either way, only the new ones are matched to their Media.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ImportScope {
    NewAndChanged,
    All,
}

/// What an import did, which its Source's import logs.
#[derive(Clone, Copy, Debug, Default)]
pub struct ImportCounts {
    /// The videos read and saved, new or changed
    pub read: u64,
    /// The new videos saved holding Parts of Media, and those saved Unmatched
    pub matched: u64,
    pub unmatched: u64,
    /// The videos left for the next import, as WatchClub couldn't see, read or match them
    pub skipped: u64,
    /// The Subtitle Files read and saved, new or changed
    pub subtitle_files_read: u64,
    /// The Subtitle Files left for the next import, as ffprobe couldn't read them
    pub subtitle_files_skipped: u64,
    /// The Media Files removed, as they're gone, and the Subtitle Files, as they're gone or can't
    /// be read anymore
    pub media_files_removed: u64,
    pub subtitle_files_removed: u64,
}

/// Brings the candidates of the Source in as Media Files: deletes the Source's Media Files it no
/// longer lists, then reads, matches and saves the new and changed ones, in batches of 20, by path.
///
/// Paths are relative to the Source's folder. A Media File is deleted only when it's gone from
/// disk, and none is when the Source lists no file, such as a Radarr that lost its library.
#[tracing::instrument(skip_all, fields(source.id = %source_id, import.scope = ?scope))]
pub async fn import(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    folder: &Path,
    source_id: SourceId,
    scope: ImportScope,
    candidates: Vec<ImportCandidate>,
) -> anyhow::Result<ImportCounts> {
    let candidates = each_path_once(candidates);
    let saved_files = store::list_saved(db, source_id, None).await?;
    let mut removed = RemovedCounts::default();

    // Of the Media Files the Source no longer lists, only those gone from disk go: one WatchClub
    // couldn't look at stays
    if !candidates.is_empty() {
        let listed: HashSet<&str> = candidates
            .iter()
            .map(|candidate| candidate.path.as_str())
            .collect();
        let no_longer_listed = saved_files
            .keys()
            .filter(|path| !listed.contains(path.as_str()))
            .cloned()
            .collect();
        let gone = disk::find_missing_files(folder, no_longer_listed).await?;
        if !gone.is_empty() {
            removed = store::delete(db, source_id, &gone).await?;
        }
    }

    let mut counts = save_candidates(
        db,
        metadata_providers,
        folder,
        source_id,
        scope,
        &candidates,
        &saved_files,
    )
    .await?;
    counts.media_files_removed = removed.media_files;
    counts.subtitle_files_removed += removed.subtitle_files;
    Ok(counts)
}

/// Brings some of the Source's files in as Media Files, the candidates, as `import` does: reads the
/// new and changed ones, matches the new ones, and saves them, by path, with their Subtitle Files.
/// It leaves the Source's other Media Files alone, even those gone from disk.
#[tracing::instrument(skip_all, fields(source.id = %source_id))]
pub async fn import_some(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    folder: &Path,
    source_id: SourceId,
    candidates: Vec<ImportCandidate>,
) -> anyhow::Result<ImportCounts> {
    let candidates = each_path_once(candidates);
    if candidates.is_empty() {
        return Ok(ImportCounts::default());
    }
    let paths: Vec<String> = candidates
        .iter()
        .map(|candidate| candidate.path.clone())
        .collect();
    let saved_files = store::list_saved(db, source_id, Some(&paths)).await?;

    save_candidates(
        db,
        metadata_providers,
        folder,
        source_id,
        ImportScope::NewAndChanged,
        &candidates,
        &saved_files,
    )
    .await
}

/// Reads, matches and saves the candidates in the scope, in batches of 20, against the Media Files
/// saved at their paths, and returns what it did.
async fn save_candidates(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    folder: &Path,
    source_id: SourceId,
    scope: ImportScope,
    candidates: &[ImportCandidate],
    saved_files: &HashMap<String, SavedMediaFile>,
) -> anyhow::Result<ImportCounts> {
    let mut counts = ImportCounts::default();
    for batch in candidates.chunks(BATCH_SIZE) {
        let mut files = Vec::with_capacity(batch.len());
        for candidate in batch {
            let saved_file = saved_files.get(&candidate.path);
            let file = identify_candidate(
                db,
                metadata_providers,
                folder,
                scope,
                candidate,
                saved_file,
                &mut counts,
            )
            .await;
            files.extend(file);
        }

        if !files.is_empty() {
            counts.subtitle_files_removed += store::save(db, source_id, &files).await?;
        }
    }
    Ok(counts)
}

impl ImportCounts {
    /// Counts what saving a file does to its video.
    fn count(&mut self, video: &VideoUpdate) {
        match video {
            VideoUpdate::Unchanged => {}
            VideoUpdate::Changed(_) => self.read += 1,
            VideoUpdate::New { parts, .. } => {
                self.read += 1;
                if parts.is_empty() {
                    self.unmatched += 1;
                } else {
                    self.matched += 1;
                }
            }
        }
    }
}

/// Checks the candidate's files on disk, against the Media File saved at its path, if any, and
/// returns what to save: its video read when it's new, changed or the scope is All, and matched
/// when it's new, and its Subtitle Files read on the same terms. None when nothing changed, or
/// when its video is skipped. It counts what it reads and skips in `counts`.
///
/// A changed video keeps its Parts: its path, which says its Media, didn't change, and a manual
/// match must survive it. A video that can't be read isn't matched, which saves the TMDB calls. A
/// Subtitle File that can't be read is left out, so that the next import tries it again.
async fn identify_candidate(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    folder: &Path,
    scope: ImportScope,
    candidate: &ImportCandidate,
    saved_file: Option<&SavedMediaFile>,
    counts: &mut ImportCounts,
) -> Option<MediaFileToSave> {
    let files = match disk::check_video(folder, &candidate.path).await {
        Ok(files) => files,
        Err(error) => return skip_video(counts, candidate, "file not seen", &error),
    };
    let unchanged_video = saved_file
        .filter(|saved| scope == ImportScope::NewAndChanged && saved.stamp == files.stamp);
    let subtitle_files_changed =
        saved_file.is_none_or(|saved| saved.subtitle_files != files.subtitle_files);
    if unchanged_video.is_some() && !subtitle_files_changed {
        return None;
    }

    let (video, video_duration) = if let Some(saved) = unchanged_video {
        (VideoUpdate::Unchanged, saved.duration)
    } else {
        let contents = match tracks::read_video(&folder.join(&candidate.path)).await {
            Ok(contents) => contents,
            Err(error) => return skip_video(counts, candidate, "video not read", &error),
        };
        let duration = contents.duration;
        if saved_file.is_some() {
            (VideoUpdate::Changed(contents), duration)
        } else {
            match matching::match_media(db, metadata_providers, &candidate.identity).await {
                Ok(parts) => (VideoUpdate::New { contents, parts }, duration),
                Err(error) => return skip_video(counts, candidate, "matching failed", &error),
            }
        }
    };
    counts.count(&video);

    let mut subtitle_files = BTreeMap::new();
    for (path, stamp) in files.subtitle_files {
        let saved_stamp = saved_file.and_then(|saved| saved.subtitle_files.get(&path));
        let text_tracks = if scope == ImportScope::NewAndChanged && saved_stamp == Some(&stamp) {
            None
        } else {
            let label = disk::subtitle_label(&candidate.path, &path);
            match tracks::read_subtitle_file(&folder.join(&path), &label, video_duration).await {
                Ok(text_tracks) => {
                    counts.subtitle_files_read += 1;
                    Some(text_tracks)
                }
                Err(error) => {
                    counts.subtitle_files_skipped += 1;
                    log_skipped(&path, "subtitle file not read", &error);
                    continue;
                }
            }
        };
        subtitle_files.insert(path, SubtitleFileToSave { stamp, text_tracks });
    }

    Some(MediaFileToSave {
        path: candidate.path.clone(),
        stamp: files.stamp,
        subtitle_files,
        video,
    })
}

/// Counts the candidate's video as skipped, logs why, such as "video not read", and returns None:
/// nothing of it is saved.
fn skip_video(
    counts: &mut ImportCounts,
    candidate: &ImportCandidate,
    reason: &str,
    error: &dyn std::fmt::Display,
) -> Option<MediaFileToSave> {
    counts.skipped += 1;
    log_skipped(&candidate.path, reason, error);
    None
}

/// Logs why the file at the path is left for the next import, such as "video not read".
fn log_skipped(path: &str, reason: &str, error: &dyn std::fmt::Display) {
    tracing::event!(
        name: "library.import.skipped",
        Level::WARN,
        file.path = %path,
        import.skip_reason = reason,
        exception.message = %format_args!("{error:#}"),
        "skipped a file, which the next import tries again",
    );
}

/// Returns the candidates in path order, each path once, as a Source can list a file twice, and
/// saving one path twice in a batch would fail it.
fn each_path_once(mut candidates: Vec<ImportCandidate>) -> Vec<ImportCandidate> {
    candidates.sort_by(|one, other| one.path.cmp(&other.path));
    candidates.dedup_by(|one, other| one.path == other.path);
    candidates
}
