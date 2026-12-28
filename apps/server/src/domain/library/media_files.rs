//! Media Files: the files that Sources bring, with their tracks, the Parts of Media they hold and
//! their Subtitle Files, which a Media Import keeps up to date.
//!
//! A Media Import lists its Source's files, then has `import` bring them in. `import` checks each
//! file on disk, and a video's subtitle files, against what the last import saved: it reads the new
//! and changed videos with ffprobe, matches the new files to the Media they hold, and saves them,
//! 20 at a time. An ebook isn't read: its format is its extension.
//! Only what changed is read again, so an import every 15 minutes costs little once a Library is
//! in. `import_some` brings in a few of a Source's files the same way, such as a requested Movie's
//! that Radarr just downloaded.
//!
//! Imports of one Source can run at once, such as a Media Import and a requested Movie's. Their
//! saves take turns and go by path, so they keep one Media File per path: at worst, both read the
//! same file.
//!
//! The Instance Administrator looks through the Media Files in the Media Browser, and fixes them:
//! a match by hand only replaces a file's Parts, which imports keep, as they only match new files.
//! Removing a Media File leaves its file on disk: the next import of its Source brings it back as a
//! new file, and matches it again. A Track Correction says what a track really is, and wins over
//! what its file says until another file replaces it.
//!
//! Users download the files, as they are on disk: `list_downloadable_files` says which ones hold a
//! Media.

mod corrections;
mod disk;
mod downloads;
mod listing;
mod store;
mod summaries;

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fmt::{self, Display, Formatter},
    path::Path,
};

use serde::{Deserialize, Serialize};
use tracing::Level;
use utoipa::ToSchema;
use uuid::Uuid;

use self::store::{
    FileContents, FileUpdate, MediaFileToSave, RemovedCounts, SavedMediaFile, SubtitleFileToSave,
};
pub use self::{
    corrections::{
        CorrectTrackError, TextTrackCorrection, correct_audio_track, correct_text_track,
    },
    downloads::{
        DownloadDetails, DownloadPart, DownloadableFile, get_file_path, list_downloadable_files,
    },
    listing::{
        DetectedAudioTrack, DetectedTextTrack, HeldPart, MediaFile, MediaFileAudioTrack,
        MediaFileContent, MediaFilePage, MediaFileQuery, MediaFileSort, MediaFileTextTrack,
        SortDirection, list,
    },
    store::{
        MatchByHandError, RemoveMediaFileError, SavedAudioTrack, SavedTextTrack, SavedVideo,
        SavedVideoTrack, VideoVersion, delete_media_file, get_video, get_video_in,
        get_video_version, list_video_versions, match_by_hand,
    },
    summaries::{VideoSummary, list_video_summaries},
};
use super::tracks::{self, VideoReading};
use crate::{
    AppContext,
    domain::{
        contents::{
            MediaType,
            matching::{self, MediaIdentity},
        },
        sources::SourceId,
    },
    utils::filesystem::extension,
};

/// The number of files an import reads and matches before it saves them, in one transaction: an
/// import that stops, such as when its job's hour runs out, loses at most this many reads
const BATCH_SIZE: usize = 20;

/// The extensions of the ebook files an import brings in
const EBOOK_EXTENSIONS: &[&str] = &["azw", "azw3", "epub", "mobi", "pdf"];

/// The unique ID of a Media File. An import keeps it while the file stays at its path.
///
/// It's a `UUIDv7`, so its order is when the file was first imported: oldest first.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    sqlx::Type,
    ToSchema,
)]
#[sqlx(transparent)]
pub struct MediaFileId(Uuid);

impl MediaFileId {
    /// Returns its 16 bytes, which a stream token carries.
    pub(crate) const fn as_bytes(&self) -> &[u8; 16] {
        self.0.as_bytes()
    }

    /// Returns the ID from the bytes [`as_bytes`](Self::as_bytes) gave.
    pub(crate) const fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(Uuid::from_bytes(bytes))
    }
}

impl Display for MediaFileId {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// A file that a Source lists, which an import saves as a Media File, with what the Source says of
/// its Media.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportCandidate {
    /// Relative to the Source's folder, so that moving the folder keeps its Media Files
    pub path: String,
    pub identity: MediaIdentity,
}

/// Returns whether an import of a Source of this Media Type brings in the file, by its name,
/// whatever the Source Type: the Library reads the videos it imports and shows the ebooks, and
/// leaves out every other file.
pub fn imports_file(media_type: MediaType, file_name: &str) -> bool {
    match media_type {
        MediaType::Movie | MediaType::TvShowEpisode | MediaType::SportsEvent => {
            tracks::imports_video(file_name)
        }
        MediaType::Ebook => imports_ebook(file_name),
    }
}

/// Returns whether the file is an ebook an import brings in, by its extension: EPUB, MOBI, AZW,
/// AZW3 or PDF.
fn imports_ebook(file_name: &str) -> bool {
    extension(file_name).is_some_and(|extension| EBOOK_EXTENSIONS.contains(&extension.as_str()))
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
    /// The files saved, new or changed, with what they hold, such as a video's tracks
    pub saved: u64,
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
/// disk, and none is when the Source lists no file, such as a Radarr that lost its library.
#[tracing::instrument(skip_all, fields(source.id = %source_id, import.scope = ?scope))]
pub async fn import(
    context: &AppContext,
    folder: &Path,
    source_id: SourceId,
    scope: ImportScope,
    candidates: Vec<ImportCandidate>,
) -> anyhow::Result<ImportCounts> {
    let candidates = each_path_once(candidates);
    let saved_files = store::list_saved(&context.db, source_id, None).await?;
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
            removed = store::delete_media_files_at_paths(context, source_id, &gone).await?;
        }
    }

    let mut counts =
        save_candidates(context, folder, source_id, scope, &candidates, &saved_files).await?;
    counts.media_files_removed = removed.media_files;
    counts.subtitle_files_removed += removed.subtitle_files;
    Ok(counts)
}

/// Brings some of the Source's files in as Media Files, the candidates, as `import` does: reads the
/// new and changed ones, matches the new ones, and saves them, by path, with their Subtitle Files.
/// It leaves the Source's other Media Files alone, even those gone from disk.
#[tracing::instrument(skip_all, fields(source.id = %source_id))]
pub async fn import_some(
    context: &AppContext,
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
    let saved_files = store::list_saved(&context.db, source_id, Some(&paths)).await?;

    save_candidates(
        context,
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
    context: &AppContext,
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
            let file =
                identify_candidate(context, folder, scope, candidate, saved_file, &mut counts)
                    .await;
            files.extend(file);
        }

        if !files.is_empty() {
            counts.subtitle_files_removed += store::save(context, source_id, &files).await?;
        }
    }
    Ok(counts)
}

impl ImportCounts {
    /// Counts what saving a file does to it.
    fn count(&mut self, update: &FileUpdate) {
        match update {
            FileUpdate::Unchanged => {}
            FileUpdate::Changed(_) => self.saved += 1,
            FileUpdate::New { parts, .. } => {
                self.saved += 1;
                if parts.is_empty() {
                    self.unmatched += 1;
                } else {
                    self.matched += 1;
                }
            }
        }
    }
}

/// Checks the candidate's file on disk, and a video's subtitle files, against the Media File saved
/// at its path, if any, and returns what to save: what the file holds when it's new, changed or the
/// scope is All, the Parts it holds when it's new, and a video's Subtitle Files read on the same
/// terms. None when nothing changed, or when the file is skipped. It counts what it saves and skips
/// in `counts`.
///
/// A changed file keeps its Parts: its path, which says its Media, didn't change, and a manual
/// match must survive it. A video that can't be read isn't matched, which saves the TMDB calls. A
/// Subtitle File that can't be read is left out, so that the next import tries it again.
async fn identify_candidate(
    context: &AppContext,
    folder: &Path,
    scope: ImportScope,
    candidate: &ImportCandidate,
    saved_file: Option<&SavedMediaFile>,
    counts: &mut ImportCounts,
) -> Option<MediaFileToSave> {
    let media_type = candidate.identity.media_type();
    let checked = match media_type {
        MediaType::Movie | MediaType::TvShowEpisode | MediaType::SportsEvent => {
            disk::check_video(folder, &candidate.path).await
        }
        MediaType::Ebook => disk::check_file(folder, &candidate.path).await,
    };
    let checked = match checked {
        Ok(checked) => checked,
        Err(error) => return skip_file(counts, candidate, "file not seen", &error),
    };
    let unchanged_file = saved_file
        .filter(|saved| scope == ImportScope::NewAndChanged && saved.stamp == checked.stamp);
    let subtitle_files_changed =
        saved_file.is_none_or(|saved| saved.subtitle_files != checked.subtitle_files);
    if unchanged_file.is_some() && !subtitle_files_changed {
        return None;
    }

    let (update, video_duration) = if let Some(saved) = unchanged_file {
        (FileUpdate::Unchanged, saved.duration)
    } else {
        let contents = match read_file(&folder.join(&candidate.path), media_type).await {
            Ok(contents) => contents,
            Err(error) => return skip_file(counts, candidate, "file not read", &error),
        };
        let duration = contents.video().map(|video| video.duration);
        if saved_file.is_some() {
            (FileUpdate::Changed(contents), duration)
        } else {
            match matching::match_media(context, &candidate.identity).await {
                Ok(parts) => (FileUpdate::New { contents, parts }, duration),
                Err(error) => return skip_file(counts, candidate, "matching failed", &error),
            }
        }
    };
    counts.count(&update);

    // Only a video has subtitle files, whose lines per minute its duration counts
    let mut subtitle_files = BTreeMap::new();
    if let Some(video_duration) = video_duration {
        for (path, stamp) in checked.subtitle_files {
            let saved_stamp = saved_file.and_then(|saved| saved.subtitle_files.get(&path));
            let text_tracks = if scope == ImportScope::NewAndChanged && saved_stamp == Some(&stamp)
            {
                None
            } else {
                let label = disk::subtitle_label(&candidate.path, &path);
                match tracks::read_subtitle_file(&folder.join(&path), &label, video_duration).await
                {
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
    }

    Some(MediaFileToSave {
        path: candidate.path.clone(),
        stamp: checked.stamp,
        subtitle_files,
        update,
    })
}

/// Returns what the file holds, as its Media Type says: a video, read with ffprobe, or an ebook,
/// which isn't read, as nothing uses what reading it would give yet: its format is its extension.
async fn read_file(path: &Path, media_type: MediaType) -> anyhow::Result<FileContents> {
    match media_type {
        MediaType::Movie | MediaType::TvShowEpisode | MediaType::SportsEvent => {
            match tracks::read_video(path).await? {
                VideoReading::Read(contents) => Ok(FileContents::Video(contents)),
                VideoReading::NeedsWholeRead(video) => {
                    anyhow::bail!("its index wasn't enough: {:#}", video.reason())
                }
            }
        }
        MediaType::Ebook => {
            // The files a Filesystem Source of Ebooks lists all have an extension
            let format = path
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(extension)
                .unwrap_or_default();
            Ok(FileContents::Ebook { format })
        }
    }
}

/// Counts the candidate's file as skipped, logs why, such as "file not read", and returns None:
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

/// Logs why the file at the path is left for the next import, such as "file not read".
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brings_in_the_ebook_formats_watchclub_supports_but_not_other_files() {
        for supported in [
            "Sandglass.epub",
            "Sandglass.PDF",
            "Sandglass.azw3",
            "Sandglass.azw",
            "Sandglass.mobi",
        ] {
            assert!(imports_file(MediaType::Ebook, supported), "{supported}");
        }
        for unsupported in [
            "Sandglass.fb2",
            "Sandglass.djvu",
            "Sandglass.cbz",
            "Sandglass.txt",
            "cover.jpg",
            "metadata.opf",
            // A video, which an Ebook Source leaves out
            "Sandglass.mkv",
        ] {
            assert!(
                !imports_file(MediaType::Ebook, unsupported),
                "{unsupported}"
            );
        }
    }

    #[test]
    fn brings_in_the_video_formats_watchclub_reads_but_not_other_files() {
        for brought_in in [
            "The Paper Comet.mkv",
            "The Paper Comet.MP4",
            "The Paper Comet.avi",
        ] {
            assert!(imports_file(MediaType::Movie, brought_in), "{brought_in}");
        }
        for left_out in [
            // Videos whose Keyframes WatchClub doesn't read
            "The Paper Comet.mov",
            "The Paper Comet.webm",
            "The Paper Comet.ts",
            "The Paper Comet.nfo",
            "The Paper Comet.en.srt",
            "The Paper Comet.epub",
            "The Paper Comet",
        ] {
            assert!(!imports_file(MediaType::Movie, left_out), "{left_out}");
        }
    }
}
