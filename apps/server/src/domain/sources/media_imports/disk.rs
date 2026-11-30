//! What the disk says of the files a Source lists: their size and times, and their Subtitle
//! Files.
//!
//! Radarr and a folder both give an import the paths of videos; only the disk says whether each is
//! there, whether it changed, and which subtitle files sit next to it. Reading a folder once for
//! every candidate in it keeps a Library of thousands of files to one read per folder.

use std::{
    collections::BTreeMap,
    fs::{self, Metadata},
    io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    time::SystemTime,
};

use anyhow::Context;
use jiff::Timestamp;

use super::ImportCandidate;
use crate::utils::filesystem::{extension, stem};

/// The extensions of the subtitle files an import brings in with their video
const SUBTITLE_EXTENSIONS: &[&str] = &["ass", "srt", "ssa", "sub", "vtt"];

/// The size and times of a file, which tell whether it changed since its last import.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FileStamp {
    pub size: i64,
    /// Its modification time, mtime: when its content was last written, which apps can set to any
    /// date
    pub modified_at: Timestamp,
    /// Its change time, ctime: when its content or details, such as its name, last changed, which
    /// only the system sets
    pub changed_at: Timestamp,
}

/// A subtitle file next to a video, as the disk has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SubtitleFile {
    /// Relative to the Source's folder, like its video's
    pub path: String,
    pub stamp: FileStamp,
}

/// A candidate the disk has, with what it says of it.
#[derive(Debug)]
pub(super) struct CandidateOnDisk {
    pub candidate: ImportCandidate,
    pub stamp: FileStamp,
    /// The subtitle files next to it, in path order
    pub subtitle_files: Vec<SubtitleFile>,
}

/// What the disk says of every candidate a Source lists.
#[derive(Debug, Default)]
pub(super) struct FolderScan {
    /// The candidates on disk, with their `FileStamp` and their Subtitle Files
    pub on_disk: Vec<CandidateOnDisk>,
    /// The paths of the candidates gone from disk
    pub missing: Vec<String>,
    /// The paths of the candidates in a folder WatchClub can't read
    pub unreadable: Vec<String>,
}

/// Returns what the disk says of the candidates, reading each one's folder once.
///
/// A candidate in a folder it can't read is `unreadable` rather than `missing`, so that an import
/// removes none of its Subtitle Files: it can't tell what's next to it.
pub(super) async fn scan_folders(
    folder: &Path,
    candidates: Vec<ImportCandidate>,
) -> anyhow::Result<FolderScan> {
    let folder = folder.to_owned();
    // Reading a folder blocks, and a large Library has thousands of them
    tokio::task::spawn_blocking(move || scan_each_folder(&folder, candidates))
        .await
        .context("failed to read the Source's folders")
}

/// Returns whether the Source's folder is a folder WatchClub can read, which an import needs
/// before it decides that a file is gone.
pub(super) async fn can_read_folder(folder: &Path) -> bool {
    tokio::fs::read_dir(folder).await.is_ok()
}

/// Returns the paths, relative to the folder, whose file is no longer on disk.
///
/// A file WatchClub can't look at, such as one in a folder it can't read, counts as there: an
/// import only removes the files it's sure are gone.
pub(super) async fn find_missing_files(
    folder: &Path,
    paths: Vec<String>,
) -> anyhow::Result<Vec<String>> {
    let folder = folder.to_owned();
    tokio::task::spawn_blocking(move || {
        paths
            .into_iter()
            .filter(|path| is_gone(&folder.join(path)))
            .collect()
    })
    .await
    .context("failed to look for the Source's files")
}

/// Returns whether nothing is at the path, which blocks.
fn is_gone(path: &Path) -> bool {
    matches!(fs::symlink_metadata(path), Err(error) if error.kind() == io::ErrorKind::NotFound)
}

/// Reads each folder the candidates are in once, which blocks, and returns what it says of them.
fn scan_each_folder(folder: &Path, candidates: Vec<ImportCandidate>) -> FolderScan {
    let mut scan = FolderScan::default();
    for (subfolder, candidates) in group_by_folder(candidates) {
        // A folder it can't read keeps its files: the import can't tell what's in it
        let Ok(entries) = read_folder(&folder.join(&subfolder)) else {
            scan.unreadable
                .extend(candidates.into_iter().map(|candidate| candidate.path));
            continue;
        };

        for candidate in candidates {
            let file_name = file_name(&candidate.path);
            let Some(stamp) = entries.get(file_name).copied() else {
                scan.missing.push(candidate.path);
                continue;
            };
            let subtitle_files = subtitle_files_of(&subfolder, file_name, &entries);
            scan.on_disk.push(CandidateOnDisk {
                candidate,
                stamp,
                subtitle_files,
            });
        }
    }

    scan
}

/// Returns the candidates in each folder, by the folder's path under the Source's.
fn group_by_folder(candidates: Vec<ImportCandidate>) -> BTreeMap<PathBuf, Vec<ImportCandidate>> {
    let mut by_folder: BTreeMap<PathBuf, Vec<ImportCandidate>> = BTreeMap::new();
    for candidate in candidates {
        let subfolder = Path::new(&candidate.path)
            .parent()
            .unwrap_or(Path::new(""))
            .to_owned();
        by_folder.entry(subfolder).or_default().push(candidate);
    }

    by_folder
}

/// Returns the `FileStamp` of each regular file in the folder, by name, which blocks.
///
/// It follows the folder when it's a symlink, a common way to keep some Movies on another disk:
/// the Instance Administrator set up both the Source's app and the folders it points at. The
/// Filesystem walk follows none, as Phoenix does, since it goes looking for videos.
fn read_folder(folder: &Path) -> io::Result<BTreeMap<String, FileStamp>> {
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        // A symlink can lead anywhere, and only `file_type` tells without following it
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !file_type.is_file() {
            continue;
        }
        if let Ok(metadata) = entry.metadata() {
            files.insert(name, file_stamp(&metadata));
        }
    }

    Ok(files)
}

/// Returns the subtitle files of the video in its folder, in path order: those whose name is the
/// video's, or starts with it and a dot, whatever the case, such as `Amélie (2001).en.forced.srt`.
fn subtitle_files_of(
    subfolder: &Path,
    video_name: &str,
    entries: &BTreeMap<String, FileStamp>,
) -> Vec<SubtitleFile> {
    let video_stem = stem(video_name).to_lowercase();

    entries
        .iter()
        .filter(|(name, _)| is_subtitle_of(name, &video_stem))
        .map(|(name, &stamp)| SubtitleFile {
            path: subfolder.join(name).to_string_lossy().into_owned(),
            stamp,
        })
        .collect()
}

/// Returns whether the file is a subtitle file of the video whose name, without its extension, is
/// `video_stem` in lowercase.
fn is_subtitle_of(file_name: &str, video_stem: &str) -> bool {
    let is_subtitle = extension(file_name)
        .is_some_and(|extension| SUBTITLE_EXTENSIONS.contains(&extension.as_str()));
    if !is_subtitle || file_name.starts_with('.') {
        return false;
    }

    let subtitle_stem = stem(file_name).to_lowercase();
    subtitle_stem == video_stem || subtitle_stem.starts_with(&format!("{video_stem}."))
}

/// Returns the name of the file at this path.
fn file_name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// Returns what the file's details say of it, with its times as Postgres keeps them, to the
/// microsecond, so that a saved `FileStamp` and a file that didn't change compare equal.
fn file_stamp(metadata: &Metadata) -> FileStamp {
    let modified_at = metadata.modified().ok().and_then(to_timestamp);
    let changed_at = Timestamp::new(
        metadata.ctime(),
        metadata.ctime_nsec().try_into().unwrap_or(0),
    );

    FileStamp {
        size: i64::try_from(metadata.len()).unwrap_or(i64::MAX),
        modified_at: truncate_to_microseconds(modified_at.unwrap_or(Timestamp::UNIX_EPOCH)),
        changed_at: truncate_to_microseconds(changed_at.unwrap_or(Timestamp::UNIX_EPOCH)),
    }
}

/// Returns the time as a Timestamp, or None for one outside the range Postgres stores, such as a
/// file whose date a broken drive gave the year 300 000.
fn to_timestamp(time: SystemTime) -> Option<Timestamp> {
    Timestamp::try_from(time).ok()
}

/// Returns the time without the fraction of a microsecond that Postgres drops.
fn truncate_to_microseconds(time: Timestamp) -> Timestamp {
    Timestamp::from_microsecond(time.as_microsecond()).unwrap_or(time)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The name of a video, without its extension, as the rule takes it
    const VIDEO_STEM: &str = "the matrix (1999)";

    #[test]
    fn takes_the_subtitle_files_that_start_with_their_videos_name() {
        let names = [
            "The Matrix (1999).srt",
            "The Matrix (1999).en.srt",
            "The Matrix (1999).fr.forced.ASS",
            "the matrix (1999).vtt",
        ];

        for name in names {
            assert!(is_subtitle_of(name, VIDEO_STEM), "{name}");
        }
    }

    #[test]
    fn leaves_out_the_files_that_arent_their_videos_subtitles() {
        let names = [
            // Another video's, whose name starts the same
            "The Matrix (1999) Reloaded.srt",
            // Not a subtitle file
            "The Matrix (1999).nfo",
            "The Matrix (1999).mkv",
            // Hidden, such as a file a copy left behind
            ".The Matrix (1999).srt",
        ];

        for name in names {
            assert!(!is_subtitle_of(name, VIDEO_STEM), "{name}");
        }
    }
}
