//! Media Files: the files that Sources bring, with their tracks, the Parts of Media they hold and
//! their Subtitle Files, which a Media Import keeps up to date.
//!
//! A Media Import lists its Source's files, then has `import` bring them in. `import` checks each
//! video on disk, against what the last import saved: it reads the new and changed ones with
//! ffprobe, matches the new ones to their Movie, and saves them, 20 at a time. Only what changed is
//! read again, so an import every 15 minutes costs little once a Library is in.

mod disk;
mod store;

use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

use tracing::Level;

use self::{
    disk::{FileStamp, SubtitleFile, VideoFiles},
    store::{MediaFileToSave, SavedMediaFile, VideoUpdate},
};
use super::tracks;
use crate::{
    db::Pool,
    domain::{
        contents::{
            matching::{self, MovieIdentity},
            metadata::MetadataProviders,
        },
        sources::SourceId,
    },
};

/// The number of files an import reads and matches before it saves them, in one transaction: an
/// import that stops, such as when its job's hour runs out, loses at most this many reads
const BATCH_SIZE: usize = 20;

/// A file that a Source lists, which an import saves as a Media File, with what the Source says of
/// its Movie.
#[derive(Debug)]
pub struct ImportCandidate {
    /// Relative to the Source's folder, so that moving the folder keeps its Media Files
    pub path: String,
    pub identity: MovieIdentity,
}

/// Which videos of its Source a Media Import reads: those not imported yet and those that changed
/// since, or all of them. Either way, only the new ones are matched to their Movie.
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
    /// The videos read, new or changed
    pub read: u64,
    /// The new videos matched to their Movie, and those Unmatched
    pub matched: u64,
    pub unmatched: u64,
    /// The videos left for the next import, as WatchClub couldn't see, read or match them
    pub skipped: u64,
    /// The Media Files and Subtitle Files removed, as they're gone
    pub media_files_removed: u64,
    pub subtitle_files_removed: u64,
    /// The Subtitle Files saved, new or changed
    pub subtitle_files_saved: u64,
}

/// What identifying a candidate found.
#[derive(Debug)]
enum Identified {
    /// A Media File to save: its video read, or its Subtitle Files changed
    // Boxed, as the other cases carry nothing
    ToSave(Box<MediaFileToSave>),
    /// Nothing that changed since its last import
    Unchanged,
    /// A video WatchClub couldn't see, read or match, which it logged, and which the next import
    /// tries again
    Skipped,
}

/// Brings the candidates of the Source in as Media Files: deletes the Source's Media Files it no
/// longer lists, then reads, matches and saves the new and changed ones, in batches of 20, by path.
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
            match identify_candidate(db, metadata_providers, folder, scope, candidate, saved_file)
                .await
            {
                Identified::ToSave(file) => {
                    counts.count(&file.video);
                    files.push(*file);
                }
                Identified::Unchanged => {}
                Identified::Skipped => counts.skipped += 1,
            }
        }

        if !files.is_empty() {
            let saved = store::save(db, source_id, &files).await?;
            counts.subtitle_files_saved += saved.subtitle_files_saved;
            counts.subtitle_files_removed += saved.subtitle_files_removed;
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
            VideoUpdate::New { media_id, .. } => {
                self.read += 1;
                if media_id.is_some() {
                    self.matched += 1;
                } else {
                    self.unmatched += 1;
                }
            }
        }
    }
}

/// Checks the candidate's files on disk, against the Media File saved at its path, if any, and
/// returns what to save: its video read when it's new, changed or the scope is All, and matched
/// when it's new.
///
/// A changed video keeps its Movie: its path, which says its Movie, didn't change, and a manual
/// match must survive it. A video that can't be read isn't matched, which saves the TMDB calls.
async fn identify_candidate(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    folder: &Path,
    scope: ImportScope,
    candidate: &ImportCandidate,
    saved_file: Option<&SavedMediaFile>,
) -> Identified {
    let files = match disk::check_video(folder, &candidate.path).await {
        Ok(files) => files,
        Err(error) => return skip(candidate, "couldn't see the file", &error),
    };
    let subtitle_files_changed = saved_file
        .is_none_or(|saved| saved.subtitle_files != stamps_by_path(&files.subtitle_files));
    let reads_video = match saved_file {
        None => true,
        Some(saved) => scope == ImportScope::All || saved.stamp != files.stamp,
    };
    if !reads_video && !subtitle_files_changed {
        return Identified::Unchanged;
    }

    let video = if reads_video {
        let contents = match tracks::read_video(&folder.join(&candidate.path)).await {
            Ok(contents) => contents,
            Err(error) => return skip(candidate, "couldn't read the video", &error),
        };
        if saved_file.is_some() {
            VideoUpdate::Changed(contents)
        } else {
            match matching::match_movie(db, metadata_providers, &candidate.identity).await {
                Ok(media_id) => VideoUpdate::New { contents, media_id },
                Err(error) => return skip(candidate, "couldn't find the video's Movie", &error),
            }
        }
    } else {
        VideoUpdate::Unchanged
    };

    let VideoFiles {
        stamp,
        subtitle_files,
    } = files;
    Identified::ToSave(Box::new(MediaFileToSave {
        path: candidate.path.clone(),
        stamp,
        subtitle_files,
        video,
    }))
}

/// Returns the `FileStamp` of each subtitle file by path, as the saved ones are.
fn stamps_by_path(subtitle_files: &[SubtitleFile]) -> HashMap<String, FileStamp> {
    subtitle_files
        .iter()
        .map(|subtitle_file| (subtitle_file.path.clone(), subtitle_file.stamp))
        .collect()
}

/// Logs why the candidate is left for the next import, and returns `Identified::Skipped`.
fn skip(candidate: &ImportCandidate, reason: &str, error: &dyn std::fmt::Display) -> Identified {
    tracing::event!(
        name: "library.import.skipped",
        Level::WARN,
        file.path = %candidate.path,
        exception.message = %format_args!("{error:#}"),
        "skipped a file, which the next import tries again: {reason}",
    );
    Identified::Skipped
}

/// Returns the candidates in path order, each path once, as a Source can list a file twice, and
/// saving one path twice in a batch would fail it.
fn each_path_once(mut candidates: Vec<ImportCandidate>) -> Vec<ImportCandidate> {
    candidates.sort_by(|one, other| one.path.cmp(&other.path));
    candidates.dedup_by(|one, other| one.path == other.path);
    candidates
}
