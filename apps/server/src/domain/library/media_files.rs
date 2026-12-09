//! Media Files: the files that Sources bring, with their tracks, the Parts of Media they hold and
//! their Subtitle Files, which a Media Import keeps up to date.
//!
//! A Media Import lists its Source's files, then has `import` bring them in. `import` checks each
//! file on disk, and a video's subtitle files, against what the last import saved: it reads the new
//! and changed videos with ffprobe, matches the new files to the Media they hold, and saves them,
//! 20 at a time. An ebook isn't read: its format is its extension.
//! Only what changed is read again, so an import every 15 minutes costs little once a Library is
//! in.

mod disk;
mod store;

use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
};

use tracing::Level;

use self::store::{FileContents, FileUpdate, MediaFileToSave, SavedMediaFile, SubtitleFileToSave};
use super::tracks;
use crate::{
    db::Pool,
    domain::{
        contents::{
            MediaType,
            matching::{self, MediaIdentity},
            metadata::MetadataProviders,
        },
        sources::SourceId,
    },
    utils::filesystem::extension,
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

/// Which files of its Source a Media Import reads: those not imported yet and those that changed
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
    /// The files read and saved, new or changed. An ebook isn't read, but saved again
    pub read: u64,
    /// The new files saved holding Parts of Media, and those saved Unmatched
    pub matched: u64,
    pub unmatched: u64,
    /// The files left for the next import, as WatchClub couldn't see, read or match them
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
/// It reads each file as its Media Type says: a video with ffprobe, and an ebook not at all.
///
/// Paths are relative to the Source's folder. A Media File is deleted only when it's gone from
/// disk, and none is when the Source lists no file, such as a Radarr that lost its library. Only
/// one import of a Source runs at a time, so what's saved doesn't change while it runs.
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
    let saved_files = store::list_saved(db, source_id).await?;
    let mut counts = ImportCounts::default();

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
            let removed = store::delete(db, source_id, &gone).await?;
            counts.media_files_removed = removed.media_files;
            counts.subtitle_files_removed = removed.subtitle_files;
        }
    }

    for batch in candidates.chunks(BATCH_SIZE) {
        let mut files = Vec::with_capacity(batch.len());
        for candidate in batch {
            let saved_file = saved_files.get(&candidate.path);
            let file = match candidate.identity.media_type() {
                MediaType::Movie | MediaType::TvShowEpisode | MediaType::SportsEvent => {
                    identify_video(
                        db,
                        metadata_providers,
                        folder,
                        scope,
                        candidate,
                        saved_file,
                        &mut counts,
                    )
                    .await
                }
                MediaType::Ebook => {
                    identify_ebook(
                        db,
                        metadata_providers,
                        folder,
                        scope,
                        candidate,
                        saved_file,
                        &mut counts,
                    )
                    .await
                }
            };
            files.extend(file);
        }

        if !files.is_empty() {
            counts.subtitle_files_removed += store::save(db, source_id, &files).await?;
        }
    }

    Ok(counts)
}

impl ImportCounts {
    /// Counts what saving a file does to it.
    fn count(&mut self, update: &FileUpdate) {
        match update {
            FileUpdate::Unchanged => {}
            FileUpdate::Changed(_) => self.read += 1,
            FileUpdate::New { parts, .. } => {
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

/// Checks the candidate's video and its subtitle files on disk, against the Media File saved at its
/// path, if any, and returns what to save: its video read when it's new, changed or the scope is
/// All, and matched when it's new, and its Subtitle Files read on the same terms. None when nothing
/// changed, or when its video is skipped. It counts what it reads and skips in `counts`.
///
/// A changed video keeps its Parts: its path, which says its Media, didn't change, and a manual
/// match must survive it. A video that can't be read isn't matched, which saves the TMDB calls. A
/// Subtitle File that can't be read is left out, so that the next import tries it again.
async fn identify_video(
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
        Err(error) => return skip_file(counts, candidate, "file not seen", &error),
    };
    let unchanged_video = saved_file
        .filter(|saved| scope == ImportScope::NewAndChanged && saved.stamp == files.stamp);
    let subtitle_files_changed =
        saved_file.is_none_or(|saved| saved.subtitle_files != files.subtitle_files);
    if unchanged_video.is_some() && !subtitle_files_changed {
        return None;
    }

    // A saved video always has its duration: one without is read again
    let saved_duration = unchanged_video.and_then(|saved| saved.duration);
    let (update, video_duration) = if let Some(duration) = saved_duration {
        (FileUpdate::Unchanged, duration)
    } else {
        let contents = match tracks::read_video(&folder.join(&candidate.path)).await {
            Ok(contents) => contents,
            Err(error) => return skip_file(counts, candidate, "video not read", &error),
        };
        let duration = contents.duration;
        let contents = FileContents::Video(contents);
        if saved_file.is_some() {
            (FileUpdate::Changed(contents), duration)
        } else {
            match matching::match_media(db, metadata_providers, &candidate.identity).await {
                Ok(parts) => (FileUpdate::New { contents, parts }, duration),
                Err(error) => return skip_file(counts, candidate, "matching failed", &error),
            }
        }
    };
    counts.count(&update);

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
        update,
    })
}

/// Checks the candidate's ebook on disk, against the Media File saved at its path, if any, and
/// returns what to save: its format, its extension, when it's new, changed or the scope is All, and
/// the Parts it holds when it's new. None when nothing changed, or when it's skipped. It counts
/// what it saves and skips in `counts`.
///
/// An ebook isn't read, as nothing uses what reading would give yet. A changed one keeps its Parts,
/// as a video does.
async fn identify_ebook(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    folder: &Path,
    scope: ImportScope,
    candidate: &ImportCandidate,
    saved_file: Option<&SavedMediaFile>,
    counts: &mut ImportCounts,
) -> Option<MediaFileToSave> {
    let stamp = match disk::check_file(folder, &candidate.path).await {
        Ok(stamp) => stamp,
        Err(error) => return skip_file(counts, candidate, "file not seen", &error),
    };
    let is_unchanged =
        saved_file.is_some_and(|saved| scope == ImportScope::NewAndChanged && saved.stamp == stamp);
    if is_unchanged {
        return None;
    }

    // The files a Filesystem Source of Ebooks lists all have an extension
    let format = extension(&candidate.path).unwrap_or_default();
    let contents = FileContents::Ebook { format };
    let update = if saved_file.is_some() {
        FileUpdate::Changed(contents)
    } else {
        match matching::match_media(db, metadata_providers, &candidate.identity).await {
            Ok(parts) => FileUpdate::New { contents, parts },
            Err(error) => return skip_file(counts, candidate, "matching failed", &error),
        }
    };
    counts.count(&update);

    Some(MediaFileToSave {
        path: candidate.path.clone(),
        stamp,
        subtitle_files: BTreeMap::new(),
        update,
    })
}

/// Counts the candidate's file as skipped, logs why, such as "video not read", and returns None:
/// nothing of it is saved.
fn skip_file(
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
