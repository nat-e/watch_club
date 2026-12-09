//! What the disk says of a Source's files: a file's size and times, and the subtitle files next to a
//! video, which tell whether it changed since its last import.

use std::{
    collections::BTreeMap,
    fs::{self, Metadata},
    io,
    os::unix::fs::MetadataExt,
    path::Path,
    time::SystemTime,
};

use anyhow::Context;
use jiff::Timestamp;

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

/// A video as the disk has it, with the subtitle files next to it.
#[derive(Debug)]
pub(super) struct VideoFiles {
    pub stamp: FileStamp,
    /// The `FileStamp` of each subtitle file, by its path, relative to the Source's folder like
    /// the video's
    pub subtitle_files: BTreeMap<String, FileStamp>,
}

/// Returns the `FileStamp` of the video at the path, relative to the folder, and its subtitle files:
/// those next to it whose name is the video's, or starts with it and a dot, whatever the case, such
/// as `Amélie (2001).en.srt`. It fails with the error that keeps WatchClub from seeing them, such as
/// a missing file or a folder it can't read.
///
/// It follows the folders on the way when they're symlinks, a common way to keep some Movies on
/// another disk, but takes only a regular file as a video or a subtitle file.
pub(super) async fn check_video(folder: &Path, path: &str) -> io::Result<VideoFiles> {
    let folder = folder.to_owned();
    let path = path.to_owned();
    // Reading the disk blocks
    tokio::task::spawn_blocking(move || check_video_blocking(&folder, &path))
        .await
        .map_err(io::Error::other)?
}

/// Returns the `FileStamp` of the file at the path, relative to the folder, such as an ebook, which
/// has no subtitle files. It fails as `check_video` does, and takes only a regular file.
pub(super) async fn check_file(folder: &Path, path: &str) -> io::Result<FileStamp> {
    let file = folder.join(path);
    // Reading the disk blocks
    tokio::task::spawn_blocking(move || {
        let metadata = fs::symlink_metadata(&file)?;
        if !metadata.is_file() {
            return Err(io::Error::other("not a regular file"));
        }
        Ok(FileStamp::from_metadata(&metadata))
    })
    .await
    .map_err(io::Error::other)?
}

/// Returns what a Subtitle File's name adds to its video's, in lowercase, such as `fr.forced` for
/// `Amélie (2001).FR.forced.srt`.
///
/// Its name starts with its video's whatever the case, so it compares them in lowercase too, which
/// can change their length, as `İ` becomes `i̇`.
pub(super) fn subtitle_label(video_path: &str, subtitle_path: &str) -> String {
    let video_stem = stem(file_name(video_path)).to_lowercase();
    let subtitle_stem = stem(file_name(subtitle_path)).to_lowercase();
    let after_video = subtitle_stem.strip_prefix(&video_stem).unwrap_or_default();
    after_video
        .strip_prefix('.')
        .unwrap_or(after_video)
        .to_owned()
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

impl FileStamp {
    /// Returns what the file's details say of it, with its times as Postgres keeps them, to the
    /// microsecond, so that a saved `FileStamp` and a file that didn't change compare equal.
    fn from_metadata(metadata: &Metadata) -> Self {
        let modified_at = metadata.modified().ok().and_then(to_timestamp);
        let changed_at = Timestamp::new(
            metadata.ctime(),
            metadata.ctime_nsec().try_into().unwrap_or(0),
        );

        Self {
            size: i64::try_from(metadata.len()).unwrap_or(i64::MAX),
            modified_at: truncate_to_microseconds(modified_at.unwrap_or(Timestamp::UNIX_EPOCH)),
            changed_at: truncate_to_microseconds(changed_at.unwrap_or(Timestamp::UNIX_EPOCH)),
        }
    }
}

/// Returns what the disk says of the video at the path and its subtitle files, which blocks.
fn check_video_blocking(folder: &Path, path: &str) -> io::Result<VideoFiles> {
    let video = folder.join(path);
    let metadata = fs::symlink_metadata(&video)?;
    if !metadata.is_file() {
        return Err(io::Error::other("not a regular file"));
    }

    let subfolder = Path::new(path).parent().unwrap_or(Path::new(""));
    let video_stem = stem(file_name(path)).to_lowercase();
    let mut subtitle_files = BTreeMap::new();
    for entry in fs::read_dir(folder.join(subfolder))? {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !is_subtitle_of(&name, &video_stem) {
            continue;
        }
        // A symlink can lead anywhere, and only `file_type` tells without following it
        if !entry.file_type().is_ok_and(|file_type| file_type.is_file()) {
            continue;
        }
        if let Ok(metadata) = entry.metadata() {
            let path = subfolder.join(&name).to_string_lossy().into_owned();
            subtitle_files.insert(path, FileStamp::from_metadata(&metadata));
        }
    }

    Ok(VideoFiles {
        stamp: FileStamp::from_metadata(&metadata),
        subtitle_files,
    })
}

/// Returns whether nothing is at the path, which blocks.
fn is_gone(path: &Path) -> bool {
    matches!(fs::symlink_metadata(path), Err(error) if error.kind() == io::ErrorKind::NotFound)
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
    fn takes_the_label_of_a_subtitle_file_after_its_videos_name() {
        let video = "Amélie (2001)/Amélie (2001).mkv";

        assert_eq!(
            subtitle_label(video, "Amélie (2001)/Amélie (2001).fr.forced.srt"),
            "fr.forced"
        );
        assert_eq!(
            subtitle_label(video, "Amélie (2001)/AMÉLIE (2001).EN.srt"),
            "en"
        );
        // Lowercase gives `İ` a combining dot
        assert_eq!(
            subtitle_label("İyi (2017).mkv", "i\u{307}yi (2017).en.srt"),
            "en"
        );
        assert_eq!(subtitle_label(video, "Amélie (2001)/Amélie (2001).srt"), "");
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
