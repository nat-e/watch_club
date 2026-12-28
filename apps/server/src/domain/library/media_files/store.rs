//! How the database stores Media Files, their tracks, the Parts they hold and their Subtitle Files,
//! with the Text Tracks in them, and how the Media Browser changes them.
//!
//! An import saves them in batches: each statement takes a whole batch with `UNNEST`, so a batch
//! costs a few statements rather than a few per file. A match by hand and a removal take their turn
//! with the Source's batches, and take their locks in the same order.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::Context;
use jiff::Timestamp;
use jiff_sqlx::ToSqlx;
use sqlx::postgres::types::PgInterval;
use sqlx_otel::QueryAnnotateExt;
use tracing::Level;
use uuid::Uuid;

use super::{MediaFileId, disk::FileStamp};
use crate::{
    AppContext,
    db::{self, Pool, Transaction},
    domain::{
        contents::{ContentId, MediaId, MediaType, matching::MatchedPart},
        library::tracks::{
            self, AudioTrack, HdrFormat, Keyframe, TextTrack, TrackId, VideoContents, VideoTrack,
        },
        requests,
        sources::{self, SourceId},
    },
};

/// A video as the last import read it: another size or modification time is another version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoVersion {
    pub media_file_id: MediaFileId,
    pub size: i64,
    pub modified_at: Timestamp,
}

/// A Media File's video as the Library saved it: where it sits on disk, how long it plays, its
/// Keyframes and tracks, and its Content's original language.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedVideo {
    pub version: VideoVersion,
    /// Where it is on disk: its Source's folder and its path
    pub path: PathBuf,
    pub duration: Duration,
    /// The whole file's, in bits per second
    pub bit_rate: i64,
    /// Those of its Default Video Track, in order
    pub keyframes: Vec<Keyframe>,
    /// The Default Video Track, the one the Player plays
    pub video_track: SavedVideoTrack,
    /// In the order the file holds them
    pub audio_tracks: Vec<SavedAudioTrack>,
    /// Those in the video first, then those of its Subtitle Files
    pub text_tracks: Vec<SavedTextTrack>,
    /// The Content it holds Parts of, if matched
    pub content_id: Option<ContentId>,
    /// The language its Content was made in, as an ISO 639-1 code, if matched
    pub original_language: Option<String>,
}

/// A Video Track saved in the Library, with the ID an import gave it.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedVideoTrack {
    pub id: TrackId,
    pub track: VideoTrack,
}

impl AsRef<VideoTrack> for SavedVideoTrack {
    fn as_ref(&self) -> &VideoTrack {
        &self.track
    }
}

/// An Audio Track saved in the Library, with the ID an import gave it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedAudioTrack {
    pub id: TrackId,
    pub track: AudioTrack,
}

/// A Text Track saved in the Library, with its ID and the file on disk it lives in: the Media
/// File's video, or one of its Subtitle Files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedTextTrack {
    pub id: TrackId,
    /// The video, or the Subtitle File under the Source's folder
    pub path: PathBuf,
    pub track: TextTrack,
}

/// The reason a match by hand failed.
#[derive(Debug, thiserror::Error)]
pub enum MatchByHandError {
    #[error("no such Media File")]
    MediaFileNotFound,
    /// A Media doesn't exist, isn't of the Source's Media Type, or is another Content's than the
    /// others
    #[error("a Media doesn't suit the Media File")]
    UnsuitableMedia,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// The reason removing a Media File failed.
#[derive(Debug, thiserror::Error)]
pub enum RemoveMediaFileError {
    #[error("no such Media File")]
    MediaFileNotFound,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// A Media File as the last import saved it, with what the disk said of it then.
#[derive(Debug)]
pub(super) struct SavedMediaFile {
    pub stamp: FileStamp,
    /// How long its video plays, which its Subtitle Files' lines per minute count. None for an
    /// ebook
    pub duration: Option<Duration>,
    /// The `FileStamp` of each of its Subtitle Files, by path
    pub subtitle_files: BTreeMap<String, FileStamp>,
}

/// A Media File's row, as `list_saved` reads it.
struct SavedFileRow {
    id: Uuid,
    path: String,
    size: i64,
    modified_at: jiff_sqlx::Timestamp,
    changed_at: jiff_sqlx::Timestamp,
    /// None for an ebook
    duration_seconds: Option<f64>,
}

/// A Subtitle File's row, as `list_saved` reads it.
struct SavedSubtitleFileRow {
    media_file_id: Uuid,
    path: String,
    size: i64,
    modified_at: jiff_sqlx::Timestamp,
    changed_at: jiff_sqlx::Timestamp,
}

/// A file to save as a Media File, with what the disk says of it and what it holds.
#[derive(Debug)]
pub(super) struct MediaFileToSave {
    /// Relative to the Source's folder
    pub path: String,
    pub stamp: FileStamp,
    /// The subtitle files next to it to save, by path: all those on disk, but the ones that can't
    /// be read
    pub subtitle_files: BTreeMap<String, SubtitleFileToSave>,
    pub update: FileUpdate,
}

/// A subtitle file to save as a Subtitle File, with what the disk says of it.
#[derive(Debug)]
pub(super) struct SubtitleFileToSave {
    pub stamp: FileStamp,
    /// Its Text Tracks, which replace its former ones, or None when it wasn't read: it keeps them
    pub text_tracks: Option<Vec<TextTrack>>,
}

/// What saving a Media File does to its file: nothing, its contents, or its contents and Parts.
#[derive(Debug)]
pub(super) enum FileUpdate {
    /// Only its Subtitle Files changed: it keeps its contents and Parts
    Unchanged,
    /// Read again: its contents, such as a video's tracks, are replaced, and it keeps its Parts, as
    /// its path says its Media
    Changed(FileContents),
    /// Read and matched: its contents are saved, and it holds these Parts, none when it's Unmatched
    New {
        contents: FileContents,
        parts: Vec<MatchedPart>,
    },
}

/// What a file holds: a video's format, duration, bit rate and tracks, or an ebook's format.
#[derive(Debug)]
pub(super) enum FileContents {
    Video(VideoContents),
    /// An ebook, which isn't read
    Ebook {
        /// Its extension, in lowercase, such as `epub`
        format: String,
    },
}

/// What deleting Media Files took away.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct RemovedCounts {
    pub media_files: u64,
    pub subtitle_files: u64,
}

/// Returns the Source's Media Files by path, those at these paths or all of them, with their
/// `FileStamp` and duration, and their Subtitle Files' `FileStamp`.
pub(super) async fn list_saved(
    db: &Pool,
    source_id: SourceId,
    paths: Option<&[String]>,
) -> anyhow::Result<HashMap<String, SavedMediaFile>> {
    // A query for each case, rather than one whose filter takes a null, which Postgres's generic
    // plan for SQLx's prepared statement would read through every Media File of the Source
    let (files, subtitle_files) = match paths {
        None => {
            let files = sqlx::query_as!(
                SavedFileRow,
                r#"
                SELECT id, path, size, modified_at, changed_at,
                    extract(epoch FROM duration)::float8 AS duration_seconds
                FROM media_files
                WHERE source_id = $1
                "#,
                source_id as SourceId,
            )
            .with_operation("SELECT", "media_files")
            .fetch_all(db)
            .await
            .context("failed to list the Source's Media Files")?;
            let subtitle_files = sqlx::query_as!(
                SavedSubtitleFileRow,
                r#"
                SELECT s.media_file_id, s.path, s.size, s.modified_at, s.changed_at
                FROM subtitle_files s
                JOIN media_files f ON f.id = s.media_file_id
                WHERE f.source_id = $1
                "#,
                source_id as SourceId,
            )
            .with_operation("SELECT", "subtitle_files")
            .fetch_all(db)
            .await
            .context("failed to list the Source's Subtitle Files")?;
            (files, subtitle_files)
        }
        Some(paths) => {
            let files = sqlx::query_as!(
                SavedFileRow,
                r#"
                SELECT id, path, size, modified_at, changed_at,
                    extract(epoch FROM duration)::float8 AS duration_seconds
                FROM media_files
                WHERE source_id = $1 AND path = ANY($2)
                "#,
                source_id as SourceId,
                paths,
            )
            .with_operation("SELECT", "media_files")
            .fetch_all(db)
            .await
            .context("failed to list the Source's Media Files")?;
            let subtitle_files = sqlx::query_as!(
                SavedSubtitleFileRow,
                r#"
                SELECT s.media_file_id, s.path, s.size, s.modified_at, s.changed_at
                FROM subtitle_files s
                JOIN media_files f ON f.id = s.media_file_id
                WHERE f.source_id = $1 AND f.path = ANY($2)
                "#,
                source_id as SourceId,
                paths,
            )
            .with_operation("SELECT", "subtitle_files")
            .fetch_all(db)
            .await
            .context("failed to list the Source's Subtitle Files")?;
            (files, subtitle_files)
        }
    };

    let mut subtitle_files_by_file: HashMap<Uuid, BTreeMap<String, FileStamp>> = HashMap::new();
    for subtitle_file in subtitle_files {
        subtitle_files_by_file
            .entry(subtitle_file.media_file_id)
            .or_default()
            .insert(
                subtitle_file.path,
                FileStamp {
                    size: subtitle_file.size,
                    modified_at: subtitle_file.modified_at.to_jiff(),
                    changed_at: subtitle_file.changed_at.to_jiff(),
                },
            );
    }

    files
        .into_iter()
        .map(|file| {
            let saved = SavedMediaFile {
                stamp: FileStamp {
                    size: file.size,
                    modified_at: file.modified_at.to_jiff(),
                    changed_at: file.changed_at.to_jiff(),
                },
                duration: file
                    .duration_seconds
                    .map(Duration::try_from_secs_f64)
                    .transpose()
                    .context("a Media File's duration doesn't fit a Duration")?,
                subtitle_files: subtitle_files_by_file.remove(&file.id).unwrap_or_default(),
            };
            Ok((file.path, saved))
        })
        .collect()
}

/// Deletes the Source's Media Files at the paths, with their tracks and Subtitle Files, and returns
/// how many Media Files and Subtitle Files went. Their Parts stay, as other Sources' files can hold
/// them.
pub(super) async fn delete_media_files_at_paths(
    context: &AppContext,
    source_id: SourceId,
    paths: &[String],
) -> anyhow::Result<RemovedCounts> {
    let deleted = sqlx::query!(
        r#"
        WITH gone AS (
            DELETE FROM media_files
            WHERE source_id = $1 AND path = ANY($2)
            RETURNING id
        ),
        -- The Contents whose Parts the files held, which the delete unlinks them from: the
        -- statement still sees the links, as its cascade only runs once it ends
        unlinked AS (
            SELECT DISTINCT m.content_id
            FROM gone
            JOIN media_file_parts f ON f.media_file_id = gone.id
            JOIN media_parts p ON p.id = f.media_part_id
            JOIN media m ON m.id = p.media_id
        )
        SELECT (SELECT count(*) FROM gone) AS "media_files!",
            -- The Subtitle Files the delete takes with it, still there to count as well
            (SELECT count(*) FROM subtitle_files WHERE media_file_id IN (SELECT id FROM gone))
                AS "subtitle_files!",
            (SELECT coalesce(array_agg(content_id), '{}') FROM unlinked)
                AS "unlinked_content_ids!: Vec<ContentId>"
        "#,
        source_id as SourceId,
        paths,
    )
    .with_operation("DELETE", "media_files")
    .fetch_one(&context.db)
    .await
    .context("failed to delete the Source's Media Files")?;

    // Their Play or Request button changed: one of them may have no file left to play
    requests::publish_availability_changes(context, &deleted.unlinked_content_ids);
    Ok(RemovedCounts {
        media_files: u64::try_from(deleted.media_files).unwrap_or(0),
        subtitle_files: u64::try_from(deleted.subtitle_files).unwrap_or(0),
    })
}

/// Saves a batch of the Source's files as Media Files, as each one's `FileUpdate` says, with
/// their Subtitle Files and the Text Tracks read, in one transaction, and returns how many Subtitle
/// Files it removed.
///
/// Two imports of the Source can run at once, and save the same files: their batches take turns,
/// as they could otherwise change the same rows in different orders, and deadlock.
pub(super) async fn save(
    context: &AppContext,
    source_id: SourceId,
    files: &[MediaFileToSave],
) -> anyhow::Result<u64> {
    let mut transaction = context
        .db
        .begin()
        .await
        .context("failed to start a transaction")?;

    // Held until the batch commits, so another batch of the Source waits for it. Unlike FOR UPDATE,
    // it doesn't hold up new rows that reference the Source, such as a Source Request, whose
    // foreign key only takes a key share
    sqlx::query!(
        "SELECT FROM sources WHERE id = $1 FOR NO KEY UPDATE",
        source_id as SourceId,
    )
    .with_operation("SELECT", "sources")
    .execute(&mut transaction)
    .await
    .context("failed to lock the Source to save its Media Files")?;

    let saved_ids = save_files(&mut transaction, source_id, files).await?;
    // A file whose row is gone, as when its Source was deleted meanwhile, has nothing left to save
    let saved: Vec<SavedFile> = files
        .iter()
        .filter_map(|file| Some((*saved_ids.by_path.get(&file.path)?, file)))
        .collect();
    // A new file that another import of the Source saved meanwhile keeps the Parts it holds, which
    // the Instance Administrator may have matched by hand since
    let matched_file_ids: Vec<Uuid> = saved
        .iter()
        .filter(|(_, file)| !file.update.new_parts().is_empty())
        .map(|(file_id, _)| *file_id)
        .collect();
    let files_with_parts = files_holding_parts(&mut transaction, &matched_file_ids).await?;
    let new_parts: Vec<FilePart> = saved
        .iter()
        .filter(|(file_id, _)| !files_with_parts.contains(file_id))
        .flat_map(|(file_id, file)| {
            let file_id = MediaFileId(*file_id);
            file.update
                .new_parts()
                .iter()
                .map(move |part| (file_id, part))
        })
        .collect();
    let saved_parts = save_parts(&mut transaction, &new_parts).await?;
    save_tracks(&mut transaction, &saved, &saved_ids.same_version).await?;
    let subtitle_files_removed = save_subtitle_files(&mut transaction, &saved).await?;

    transaction
        .commit()
        .await
        .context("failed to save the Media Files")?;

    // Their Play or Request button now offers Play
    requests::publish_availability_changes(context, &saved_parts.content_ids_in_library);
    Ok(subtitle_files_removed)
}

/// A file of the batch, with the ID of its Media File.
type SavedFile<'a> = (Uuid, &'a MediaFileToSave);

/// The IDs of the Media Files that a batch saved.
struct SavedFileIds {
    by_path: HashMap<String, Uuid>,
    /// Those whose size and modification time didn't change: the version saved before, whose Track
    /// Corrections stay, as opposed to a file that replaced it
    same_version: Vec<Uuid>,
}

/// A Part that a Media File holds, with the ID of the Media File.
type FilePart<'a> = (MediaFileId, &'a MatchedPart);

/// The number of a Media's first Part, which is the whole of most Media, and which a file matched
/// by hand holds
const FIRST_PART_NUMBER: i32 = 1;

/// Matches the Media File by hand: it holds the first Part of each Media in place of its Parts, and
/// no Media leaves it Unmatched. A Part that doesn't exist yet, such as a Sports Event's, is
/// created, and a Content that joins the Library gets its date.
#[tracing::instrument(
    skip_all,
    fields(media_file.id = %media_file_id, media.count = media_ids.len()),
)]
pub async fn match_by_hand(
    context: &AppContext,
    media_file_id: MediaFileId,
    media_ids: &BTreeSet<MediaId>,
) -> Result<(), MatchByHandError> {
    let media_ids: Vec<MediaId> = media_ids.iter().copied().collect();
    let mut transaction = context
        .db
        .begin()
        .await
        .context("failed to start a transaction")?;
    let media_type = lock_source_of(&mut transaction, media_file_id)
        .await?
        .ok_or(MatchByHandError::MediaFileNotFound)?;

    let is_suitable = sqlx::query_scalar!(
        r#"
        SELECT count(*) = cardinality($1::uuid[]) AND count(DISTINCT content_id) <= 1
            AS "is_suitable!"
        FROM media
        WHERE id = ANY($1) AND media_type = $2
        "#,
        &media_ids as &[MediaId],
        media_type as MediaType,
    )
    .with_operation("SELECT", "media")
    .fetch_one(&mut transaction)
    .await
    .context("failed to check the Media to match")?;
    if !is_suitable {
        return Err(MatchByHandError::UnsuitableMedia);
    }

    // Links the new Parts before unlinking the others, so that the Contents and Media are locked
    // before the links, which deleting a Media cascades to, as a Content's refresh locks them
    let first_parts: Vec<MatchedPart> = media_ids
        .iter()
        .map(|media_id| MatchedPart {
            media_id: *media_id,
            number: FIRST_PART_NUMBER,
            name: None,
        })
        .collect();
    let file_parts: Vec<FilePart> = first_parts
        .iter()
        .map(|part| (media_file_id, part))
        .collect();
    let saved_parts = save_parts(&mut transaction, &file_parts).await?;
    // A Media deleted since the check, which the file can't hold
    if media_ids
        .iter()
        .any(|media_id| !saved_parts.found_media.contains(media_id))
    {
        return Err(MatchByHandError::UnsuitableMedia);
    }
    // The Contents whose Parts it held until now, which it leaves
    let unlinked_content_ids = sqlx::query_scalar!(
        r#"
        WITH unlinked AS (
            DELETE FROM media_file_parts
            WHERE media_file_id = $1
                AND media_part_id NOT IN (
                    SELECT id FROM media_parts WHERE media_id = ANY($2) AND number = $3
                )
            RETURNING media_part_id
        )
        SELECT DISTINCT m.content_id
        FROM unlinked
        JOIN media_parts p ON p.id = unlinked.media_part_id
        JOIN media m ON m.id = p.media_id
        "#,
        media_file_id as MediaFileId,
        &media_ids as &[MediaId],
        FIRST_PART_NUMBER,
    )
    .with_operation("DELETE", "media_file_parts")
    .fetch_all(&mut transaction)
    .await
    .context("failed to unlink the Media File from its former Parts")?;

    transaction
        .commit()
        .await
        .context("failed to match the Media File by hand")?;

    // The Contents it plays now, and those it left, whose Play or Request button changed. A
    // Content it still holds a Part of is in both, and hears about it once
    let changed_content_ids: Vec<ContentId> = saved_parts
        .content_ids_in_library
        .iter()
        .chain(&unlinked_content_ids)
        .copied()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    requests::publish_availability_changes(context, &changed_content_ids);
    // So that a wrong match can be traced back
    tracing::event!(
        name: "library.media_file.matched_by_hand",
        Level::INFO,
        media_file.id = %media_file_id,
        media.ids = ?media_ids,
        "matched a Media File by hand",
    );
    Ok(())
}

/// Deletes the Media File, with its tracks and Subtitle Files. Its file stays on disk, and the next
/// Media Import of its Source brings it back.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn delete_media_file(
    context: &AppContext,
    media_file_id: MediaFileId,
) -> Result<(), RemoveMediaFileError> {
    let mut transaction = context
        .db
        .begin()
        .await
        .context("failed to start a transaction")?;
    lock_source_of(&mut transaction, media_file_id)
        .await?
        .ok_or(RemoveMediaFileError::MediaFileNotFound)?;

    // The Contents whose Parts it held, which the delete unlinks it from: the statement still sees
    // the links, as its cascade only runs once it ends
    let unlinked_content_ids = sqlx::query_scalar!(
        r#"
        WITH gone AS (
            DELETE FROM media_files WHERE id = $1
            RETURNING id
        )
        SELECT DISTINCT m.content_id
        FROM gone
        JOIN media_file_parts f ON f.media_file_id = gone.id
        JOIN media_parts p ON p.id = f.media_part_id
        JOIN media m ON m.id = p.media_id
        "#,
        media_file_id as MediaFileId,
    )
    .with_operation("DELETE", "media_files")
    .fetch_all(&mut transaction)
    .await
    .context("failed to delete the Media File")?;

    transaction
        .commit()
        .await
        .context("failed to remove the Media File")?;

    // Their Play or Request button changed: one of them may have no file left to play
    requests::publish_availability_changes(context, &unlinked_content_ids);
    tracing::event!(
        name: "library.media_file.removed",
        Level::INFO,
        media_file.id = %media_file_id,
        "removed a Media File, whose file stays on disk",
    );
    Ok(())
}

/// Locks the Media File's Source, as an import's batch does, until the transaction ends, so that a
/// change to the file takes its turn with the Source's batches, and returns the Source's Media
/// Type, or None when there's no such Media File. It also keeps an import from deleting the file
/// meanwhile.
async fn lock_source_of(
    transaction: &mut Transaction,
    media_file_id: MediaFileId,
) -> anyhow::Result<Option<MediaType>> {
    sqlx::query_scalar!(
        r#"
        SELECT s.media_type
        FROM media_files f
        JOIN sources s ON s.id = f.source_id
        WHERE f.id = $1
        FOR NO KEY UPDATE OF s
        FOR KEY SHARE OF f
        "#,
        media_file_id as MediaFileId,
    )
    .with_operation("SELECT", "sources")
    .fetch_optional(&mut *transaction)
    .await
    .context("failed to lock the Media File's Source")
}

/// Returns those of the Media Files that hold Parts.
async fn files_holding_parts(
    transaction: &mut Transaction,
    file_ids: &[Uuid],
) -> anyhow::Result<HashSet<Uuid>> {
    if file_ids.is_empty() {
        return Ok(HashSet::new());
    }
    let holding = sqlx::query_scalar!(
        "SELECT DISTINCT media_file_id FROM media_file_parts WHERE media_file_id = ANY($1)",
        file_ids,
    )
    .with_operation("SELECT", "media_file_parts")
    .fetch_all(&mut *transaction)
    .await
    .context("failed to find the Media Files that hold Parts")?;
    Ok(holding.into_iter().collect())
}

impl FileUpdate {
    /// Returns what the file holds, or None when it wasn't read.
    fn contents(&self) -> Option<&FileContents> {
        match self {
            Self::Unchanged => None,
            Self::Changed(contents) | Self::New { contents, .. } => Some(contents),
        }
    }

    /// Returns the Parts a new file holds, or none for a file saved before, which keeps its own.
    fn new_parts(&self) -> &[MatchedPart] {
        match self {
            Self::New { parts, .. } => parts,
            Self::Unchanged | Self::Changed(_) => &[],
        }
    }
}

impl FileContents {
    /// Returns the file's format: ffprobe's name of a video's container, or an ebook's extension.
    fn format(&self) -> &str {
        match self {
            Self::Video(video) => &video.format,
            Self::Ebook { format } => format,
        }
    }

    /// Returns what reading the video found, or None for an ebook.
    pub(super) fn video(&self) -> Option<&VideoContents> {
        match self {
            Self::Video(video) => Some(video),
            Self::Ebook { .. } => None,
        }
    }
}

/// Inserts or updates the Media Files that were read, with their `FileStamp`, what they hold and
/// a video's Keyframes, and returns the IDs of the batch's files. The others didn't change.
///
/// The Keyframes of every video of the batch go in three arrays, one row each, which the statement
/// gathers back into the two arrays a Media File holds: Postgres only takes an array of arrays
/// when they all have the same length.
async fn save_files(
    transaction: &mut Transaction,
    source_id: SourceId,
    files: &[MediaFileToSave],
) -> anyhow::Result<SavedFileIds> {
    let mut paths = Vec::with_capacity(files.len());
    let mut sizes = Vec::with_capacity(files.len());
    let mut modified_at = Vec::with_capacity(files.len());
    let mut changed_at = Vec::with_capacity(files.len());
    let mut formats = Vec::with_capacity(files.len());
    let mut durations = Vec::with_capacity(files.len());
    let mut bit_rates = Vec::with_capacity(files.len());
    let mut keyframe_files = Vec::new();
    let mut keyframe_times = Vec::new();
    let mut keyframe_bytes = Vec::new();

    let unchanged_paths: Vec<&str> = files
        .iter()
        .filter(|file| file.update.contents().is_none())
        .map(|file| file.path.as_str())
        .collect();
    let read_files = files
        .iter()
        .filter_map(|file| Some((file, file.update.contents()?)));
    for (place, (file, contents)) in read_files.enumerate() {
        paths.push(file.path.as_str());
        sizes.push(file.stamp.size);
        modified_at.push(file.stamp.modified_at.to_sqlx());
        changed_at.push(file.stamp.changed_at.to_sqlx());
        formats.push(contents.format());
        // An ebook has none of these
        let video = contents.video();
        durations.push(
            video
                .map(|video| PgInterval::try_from(video.duration))
                .transpose()
                .map_err(|error| {
                    anyhow::anyhow!("a video lasts longer than Postgres stores: {error}")
                })?,
        );
        bit_rates.push(video.map(|video| video.bit_rate));

        // Each Keyframe says which file of the batch it belongs to, which Postgres counts from 1
        let file_number = i32::try_from(place + 1).context("a batch holds too many files")?;
        for keyframe in video.into_iter().flat_map(|video| &video.keyframes) {
            keyframe_files.push(file_number);
            keyframe_times.push(keyframe.time.as_secs_f64());
            // Each Keyframe holds bytes of a file, which never has more than a bigint counts
            keyframe_bytes.push(i64::try_from(keyframe.bytes).with_context(|| {
                format!(
                    "a Keyframe of {} holds more bytes than Postgres stores",
                    file.path
                )
            })?);
        }
    }

    let saved = sqlx::query!(
        r#"
        WITH keyframes AS (
            SELECT file_number,
                array_agg(time ORDER BY place) AS times,
                array_agg(bytes ORDER BY place) AS bytes
            FROM UNNEST($9::integer[], $10::double precision[], $11::bigint[])
                WITH ORDINALITY AS keyframe (file_number, time, bytes, place)
            GROUP BY file_number
        ),
        read AS (
            INSERT INTO media_files (
                source_id, path, size, modified_at, changed_at, format, duration, bit_rate,
                keyframe_times, keyframe_bytes
            )
            SELECT $1, file.path, file.size, file.modified_at, file.changed_at, file.format,
                file.duration, file.bit_rate, keyframes.times, keyframes.bytes
            FROM UNNEST(
                $2::text[], $3::bigint[], $4::timestamptz[], $5::timestamptz[], $6::text[],
                $7::interval[], $8::bigint[]
            ) WITH ORDINALITY AS file (
                path, size, modified_at, changed_at, format, duration, bit_rate, number
            )
            LEFT JOIN keyframes ON keyframes.file_number = file.number
            ON CONFLICT (source_id, path) DO UPDATE
            SET size = EXCLUDED.size,
                modified_at = EXCLUDED.modified_at,
                changed_at = EXCLUDED.changed_at,
                format = EXCLUDED.format,
                duration = EXCLUDED.duration,
                bit_rate = EXCLUDED.bit_rate,
                keyframe_times = EXCLUDED.keyframe_times,
                keyframe_bytes = EXCLUDED.keyframe_bytes
            -- A new file has no old size nor time, which are then null
            RETURNING id, path,
                (old.size, old.modified_at) IS NOT DISTINCT FROM (new.size, new.modified_at)
                    AS is_same_version
        )
        SELECT id AS "id!", path AS "path!", is_same_version AS "is_same_version!" FROM read
        UNION ALL
        SELECT id, path, true FROM media_files WHERE source_id = $1 AND path = ANY($12)
        "#,
        source_id as SourceId,
        &paths as &[&str],
        &sizes,
        &modified_at as &[jiff_sqlx::Timestamp],
        &changed_at as &[jiff_sqlx::Timestamp],
        &formats as &[&str],
        &durations as &[Option<PgInterval>],
        &bit_rates as &[Option<i64>],
        &keyframe_files,
        &keyframe_times,
        &keyframe_bytes,
        &unchanged_paths as &[&str],
    )
    .with_operation("INSERT", "media_files")
    .fetch_all(&mut *transaction)
    .await
    .context("failed to save the Media Files")?;

    Ok(SavedFileIds {
        same_version: saved
            .iter()
            .filter(|row| row.is_same_version)
            .map(|row| row.id)
            .collect(),
        by_path: saved.into_iter().map(|row| (row.path, row.id)).collect(),
    })
}

/// What saving the Parts the Media Files hold did: the Media it found, which leave out those
/// deleted meanwhile, and the Contents of those Media, which are in the Library.
#[derive(Debug, Default)]
struct SavedParts {
    found_media: HashSet<MediaId>,
    /// The Contents the files now hold Parts of: their Play or Request button offers Play
    content_ids_in_library: Vec<ContentId>,
}

/// Links the Media Files to the Parts they hold, which it inserts unless they exist, besides the
/// Parts they already hold. A Part without a name gets one that a file gives, and keeps it. The
/// Contents that join the Library get their date.
async fn save_parts(
    transaction: &mut Transaction,
    parts: &[FilePart<'_>],
) -> anyhow::Result<SavedParts> {
    if parts.is_empty() {
        return Ok(SavedParts::default());
    }
    let mut file_ids = Vec::with_capacity(parts.len());
    let mut media_ids = Vec::with_capacity(parts.len());
    let mut part_numbers = Vec::with_capacity(parts.len());
    let mut part_names = Vec::with_capacity(parts.len());
    for (file_id, part) in parts {
        file_ids.push(*file_id);
        media_ids.push(part.media_id);
        part_numbers.push(part.number);
        part_names.push(part.name.as_deref());
    }

    // The Media the files matched, each named once however many files hold it
    let matched_media_ids: Vec<MediaId> = media_ids
        .iter()
        .copied()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();

    // Dates the Contents that join the Library. Before locking their Media, as saving a Content
    // locks its row then its Media: taking them in the same order can't deadlock, and nor can two
    // imports, which lock the rows by ID
    sqlx::query!(
        r#"
        WITH joining AS (
            SELECT id
            FROM contents
            WHERE added_to_library_at IS NULL
                AND id IN (SELECT content_id FROM media WHERE id = ANY($1))
            ORDER BY id
            FOR UPDATE
        )
        UPDATE contents c
        SET added_to_library_at = now()
        FROM joining
        WHERE c.id = joining.id
        "#,
        &matched_media_ids as &[MediaId],
    )
    .with_operation("UPDATE", "contents")
    .execute(&mut *transaction)
    .await
    .context("failed to date the Contents that join the Library")?;

    // Two Sources can bring the same Media, so their imports must take it in one order, here by
    // ID, or they deadlock. The lock holds them until the transaction ends, so a Media deleted
    // meanwhile is left out of everything below, and the files don't get its Parts
    let locked_media = sqlx::query!(
        "SELECT id, content_id FROM media WHERE id = ANY($1) ORDER BY id FOR KEY SHARE",
        &matched_media_ids as &[MediaId],
    )
    .with_operation("SELECT", "media")
    .fetch_all(&mut *transaction)
    .await
    .context("failed to lock the Media the files hold")?;

    // Inserts the Parts the files find for the first time, and names those without a name, each
    // once, with a name when a file gives one. It leaves out the Parts that stay as they are, so
    // as not to lock them until the batch commits. The join leaves out the Media gone before the
    // lock
    sqlx::query!(
        r#"
        WITH matched AS (
            SELECT DISTINCT ON (matched.media_id, matched.number)
                matched.media_id, matched.number, matched.name
            FROM UNNEST($1::uuid[], $2::integer[], $3::text[]) AS matched (media_id, number, name)
            JOIN media m ON m.id = matched.media_id
            ORDER BY matched.media_id, matched.number, matched.name NULLS LAST
        )
        INSERT INTO media_parts (media_id, number, name)
        SELECT matched.media_id, matched.number, matched.name
        FROM matched
        WHERE NOT EXISTS (
            SELECT FROM media_parts part
            WHERE part.media_id = matched.media_id AND part.number = matched.number
                AND (part.name IS NOT NULL OR matched.name IS NULL)
        )
        ORDER BY matched.media_id, matched.number
        ON CONFLICT (media_id, number) DO UPDATE
        SET name = excluded.name
        WHERE media_parts.name IS NULL AND excluded.name IS NOT NULL
        "#,
        &media_ids as &[MediaId],
        &part_numbers,
        &part_names as &[Option<&str>],
    )
    .with_operation("INSERT", "media_parts")
    .execute(&mut *transaction)
    .await
    .context("failed to save the Parts the files hold")?;

    // A Media gone before the lock has no Part, which its files don't get. A link that exists stays,
    // such as one a file matched by hand to the Part it held
    sqlx::query!(
        r#"
        INSERT INTO media_file_parts (media_file_id, media_part_id)
        SELECT matched.media_file_id, part.id
        FROM UNNEST($1::uuid[], $2::uuid[], $3::integer[])
            AS matched (media_file_id, media_id, number)
        JOIN media_parts part ON part.media_id = matched.media_id AND part.number = matched.number
        ON CONFLICT (media_file_id, media_part_id) DO NOTHING
        "#,
        &file_ids as &[MediaFileId],
        &media_ids as &[MediaId],
        &part_numbers,
    )
    .with_operation("INSERT", "media_file_parts")
    .execute(&mut *transaction)
    .await
    .context("failed to save the Parts the Media Files hold")?;

    // Whatever the files hold a Part of is in the Library, whether it joined it just now or was
    // already in it
    let content_ids_in_library: HashSet<ContentId> =
        locked_media.iter().map(|media| media.content_id).collect();
    Ok(SavedParts {
        found_media: locked_media.iter().map(|media| media.id).collect(),
        content_ids_in_library: content_ids_in_library.into_iter().collect(),
    })
}

/// Replaces the Video and Audio Tracks of the files whose video was read, and the Text Tracks in
/// their video. The tracks of the `same_version_ids` files keep their Track Corrections.
async fn save_tracks(
    transaction: &mut Transaction,
    files: &[SavedFile<'_>],
    same_version_ids: &[Uuid],
) -> anyhow::Result<()> {
    let read: Vec<(Uuid, &VideoContents)> = files
        .iter()
        .filter_map(|(file_id, file)| Some((*file_id, file.update.contents()?.video()?)))
        .collect();
    if read.is_empty() {
        return Ok(());
    }
    let read_file_ids: Vec<Uuid> = read.iter().map(|(file_id, _)| *file_id).collect();

    sqlx::query!(
        "DELETE FROM video_tracks WHERE media_file_id = ANY($1)",
        &read_file_ids,
    )
    .with_operation("DELETE", "video_tracks")
    .execute(&mut *transaction)
    .await
    .context("failed to delete the former Video Tracks")?;
    let audio_corrections: HashMap<TrackPlace, String> = sqlx::query!(
        r#"
        WITH former AS (
            DELETE FROM audio_tracks
            WHERE media_file_id = ANY($1)
            RETURNING media_file_id, stream_index, corrected_language
        )
        SELECT media_file_id AS "file_id!", stream_index AS "stream_index!",
            corrected_language AS "language!"
        FROM former
        WHERE media_file_id = ANY($2) AND corrected_language IS NOT NULL
        "#,
        &read_file_ids,
        same_version_ids,
    )
    .with_operation("DELETE", "audio_tracks")
    .fetch_all(&mut *transaction)
    .await
    .context("failed to delete the former Audio Tracks")?
    .into_iter()
    .map(|row| ((row.file_id, row.stream_index), row.language))
    .collect();
    let text_corrections = sqlx::query_as!(
        FormerTextTrack,
        r#"
        WITH former AS (
            DELETE FROM text_tracks
            WHERE media_file_id = ANY($1) AND subtitle_file_id IS NULL
            RETURNING media_file_id, stream_index, corrected_language, corrected_is_forced,
                corrected_is_sdh
        )
        SELECT media_file_id AS "file_id!", stream_index AS "stream_index!", corrected_language,
            corrected_is_forced, corrected_is_sdh
        FROM former
        WHERE media_file_id = ANY($2)
            AND num_nonnulls(corrected_language, corrected_is_forced, corrected_is_sdh) > 0
        "#,
        &read_file_ids,
        same_version_ids,
    )
    .with_operation("DELETE", "text_tracks")
    .fetch_all(&mut *transaction)
    .await
    .context("failed to delete the former Text Tracks of the videos")?;

    insert_video_tracks(transaction, &read).await?;
    insert_audio_tracks(transaction, &read, &audio_corrections).await?;
    let text_tracks: Vec<TextTrackToInsert> = read
        .iter()
        .flat_map(|(file_id, contents)| {
            contents
                .text_tracks
                .iter()
                .map(move |track| (*file_id, None, track))
        })
        .collect();
    insert_text_tracks(transaction, &text_tracks, text_corrections).await
}

/// A track's place, which stays when an import reads its file again, unlike its ID: the ID of its
/// Media File, or of the Subtitle File it's in, and its place among that file's streams.
type TrackPlace = (Uuid, i32);

/// The Track Correction of a Text Track that an import deleted, with the track's place. A detail is
/// None when it was as the file says.
struct FormerTextTrack {
    /// The Media File's, or the Subtitle File's when the track was in one
    file_id: Uuid,
    stream_index: i32,
    corrected_language: Option<String>,
    corrected_is_forced: Option<bool>,
    corrected_is_sdh: Option<bool>,
}

/// Inserts the Video Tracks of the files read.
async fn insert_video_tracks(
    transaction: &mut Transaction,
    read: &[(Uuid, &VideoContents)],
) -> anyhow::Result<()> {
    let tracks = read.iter().flat_map(|(file_id, contents)| {
        contents
            .video_tracks
            .iter()
            .map(move |track| (*file_id, track))
    });
    let mut file_ids = Vec::new();
    let mut stream_indexes = Vec::new();
    let mut codecs = Vec::new();
    let mut profiles = Vec::new();
    let mut levels = Vec::new();
    let mut widths = Vec::new();
    let mut heights = Vec::new();
    let mut frame_rates = Vec::new();
    let mut bit_rates = Vec::new();
    let mut bit_depths = Vec::new();
    let mut hdr_formats = Vec::new();
    let mut defaults = Vec::new();
    for (file_id, track) in tracks {
        file_ids.push(file_id);
        stream_indexes.push(track.stream_index);
        codecs.push(track.codec.as_str());
        profiles.push(track.profile.as_deref());
        levels.push(track.level);
        widths.push(track.width);
        heights.push(track.height);
        frame_rates.push(track.frame_rate);
        bit_rates.push(track.bit_rate);
        bit_depths.push(track.bit_depth);
        hdr_formats.push(track.hdr_format);
        defaults.push(track.is_default);
    }

    sqlx::query!(
        r#"
        INSERT INTO video_tracks (
            media_file_id, stream_index, codec, profile, level, width, height, frame_rate,
            bit_rate, bit_depth, hdr_format, is_default
        )
        SELECT *
        FROM UNNEST(
            $1::uuid[], $2::integer[], $3::text[], $4::text[], $5::integer[], $6::integer[],
            $7::integer[], $8::double precision[], $9::bigint[], $10::integer[],
            $11::hdr_format[], $12::boolean[]
        )
        "#,
        &file_ids,
        &stream_indexes,
        &codecs as &[&str],
        &profiles as &[Option<&str>],
        &levels as &[Option<i32>],
        &widths,
        &heights,
        &frame_rates as &[Option<f64>],
        &bit_rates as &[Option<i64>],
        &bit_depths as &[Option<i32>],
        &hdr_formats as &[Option<HdrFormat>],
        &defaults,
    )
    .with_operation("INSERT", "video_tracks")
    .execute(&mut *transaction)
    .await
    .context("failed to save the Video Tracks")?;

    Ok(())
}

/// Inserts the Audio Tracks of the files read, with the corrected languages of those that had one,
/// unless their file now says the same.
async fn insert_audio_tracks(
    transaction: &mut Transaction,
    read: &[(Uuid, &VideoContents)],
    corrected_languages: &HashMap<TrackPlace, String>,
) -> anyhow::Result<()> {
    let tracks = read.iter().flat_map(|(file_id, contents)| {
        contents
            .audio_tracks
            .iter()
            .map(move |track| (*file_id, track))
    });
    let mut file_ids = Vec::new();
    let mut stream_indexes = Vec::new();
    let mut codecs = Vec::new();
    let mut languages = Vec::new();
    let mut titles = Vec::new();
    let mut channels = Vec::new();
    let mut defaults = Vec::new();
    let mut commentaries = Vec::new();
    let mut audio_descriptions = Vec::new();
    let mut corrections = Vec::new();
    for (file_id, track) in tracks {
        file_ids.push(file_id);
        stream_indexes.push(track.stream_index);
        codecs.push(track.codec.as_str());
        languages.push(track.language.as_deref());
        titles.push(track.title.as_deref());
        channels.push(track.channels);
        defaults.push(track.is_default);
        commentaries.push(track.is_commentary);
        audio_descriptions.push(track.is_audio_description);
        corrections.push(
            corrected_languages
                .get(&(file_id, track.stream_index))
                .map(String::as_str),
        );
    }

    sqlx::query!(
        r#"
        INSERT INTO audio_tracks (
            media_file_id, stream_index, codec, language, title, channels, is_default,
            is_commentary, is_audio_description, corrected_language
        )
        SELECT media_file_id, stream_index, codec, language, title, channels, is_default,
            is_commentary, is_audio_description, nullif(corrected_language, language)
        FROM UNNEST(
            $1::uuid[], $2::integer[], $3::text[], $4::text[], $5::text[], $6::integer[],
            $7::boolean[], $8::boolean[], $9::boolean[], $10::text[]
        ) AS track (
            media_file_id, stream_index, codec, language, title, channels, is_default,
            is_commentary, is_audio_description, corrected_language
        )
        "#,
        &file_ids,
        &stream_indexes,
        &codecs as &[&str],
        &languages as &[Option<&str>],
        &titles as &[Option<&str>],
        &channels as &[Option<i32>],
        &defaults,
        &commentaries,
        &audio_descriptions,
        &corrections as &[Option<&str>],
    )
    .with_operation("INSERT", "audio_tracks")
    .execute(&mut *transaction)
    .await
    .context("failed to save the Audio Tracks")?;

    Ok(())
}

/// Inserts or updates the Subtitle Files of the batch's files, keeping their IDs, deletes the others
/// with their Text Tracks, as they're gone or can't be read, and replaces the Text Tracks of those
/// read, which keep their Track Corrections unless another file replaced theirs. Returns how many
/// Subtitle Files it deleted.
async fn save_subtitle_files(
    transaction: &mut Transaction,
    files: &[SavedFile<'_>],
) -> anyhow::Result<u64> {
    let saved_file_ids: Vec<Uuid> = files.iter().map(|(file_id, _)| *file_id).collect();
    let mut media_file_ids = Vec::new();
    let mut paths = Vec::new();
    let mut sizes = Vec::new();
    let mut modified_at = Vec::new();
    let mut changed_at = Vec::new();
    for (file_id, file) in files {
        for (path, subtitle_file) in &file.subtitle_files {
            media_file_ids.push(*file_id);
            paths.push(path.as_str());
            sizes.push(subtitle_file.stamp.size);
            modified_at.push(subtitle_file.stamp.modified_at.to_sqlx());
            changed_at.push(subtitle_file.stamp.changed_at.to_sqlx());
        }
    }

    let saved = sqlx::query!(
        r#"
        INSERT INTO subtitle_files (media_file_id, path, size, modified_at, changed_at)
        SELECT *
        FROM UNNEST($1::uuid[], $2::text[], $3::bigint[], $4::timestamptz[], $5::timestamptz[])
        ON CONFLICT (media_file_id, path) DO UPDATE
        SET size = EXCLUDED.size,
            modified_at = EXCLUDED.modified_at,
            changed_at = EXCLUDED.changed_at
        -- A new Subtitle File has no old size nor time, which are then null
        RETURNING id, media_file_id, path,
            (old.size, old.modified_at) IS NOT DISTINCT FROM (new.size, new.modified_at)
                AS "is_same_version!"
        "#,
        &media_file_ids,
        &paths as &[&str],
        &sizes,
        &modified_at as &[jiff_sqlx::Timestamp],
        &changed_at as &[jiff_sqlx::Timestamp],
    )
    .with_operation("INSERT", "subtitle_files")
    .fetch_all(&mut *transaction)
    .await
    .context("failed to save the Subtitle Files")?;
    let subtitle_file_ids: HashMap<(Uuid, &str), Uuid> = saved
        .iter()
        .map(|row| ((row.media_file_id, row.path.as_str()), row.id))
        .collect();
    let same_version_ids: Vec<Uuid> = saved
        .iter()
        .filter(|row| row.is_same_version)
        .map(|row| row.id)
        .collect();

    let removed = sqlx::query!(
        r#"
        DELETE FROM subtitle_files s
        WHERE s.media_file_id = ANY($1)
            AND NOT EXISTS (
                SELECT
                FROM UNNEST($2::uuid[], $3::text[]) AS listed (media_file_id, path)
                WHERE listed.media_file_id = s.media_file_id AND listed.path = s.path
            )
        "#,
        &saved_file_ids,
        &media_file_ids,
        &paths as &[&str],
    )
    .with_operation("DELETE", "subtitle_files")
    .execute(&mut *transaction)
    .await
    .context("failed to delete the Subtitle Files that are gone")?;

    // The Text Tracks of the Subtitle Files read
    let mut read_subtitle_file_ids = Vec::new();
    let mut text_tracks: Vec<TextTrackToInsert> = Vec::new();
    for (file_id, file) in files {
        for (path, subtitle_file) in &file.subtitle_files {
            let Some(tracks) = &subtitle_file.text_tracks else {
                continue;
            };
            let Some(subtitle_file_id) = subtitle_file_ids.get(&(*file_id, path.as_str())) else {
                continue;
            };
            read_subtitle_file_ids.push(*subtitle_file_id);
            text_tracks.extend(
                tracks
                    .iter()
                    .map(|track| (*file_id, Some(*subtitle_file_id), track)),
            );
        }
    }
    let corrections = sqlx::query_as!(
        FormerTextTrack,
        r#"
        WITH former AS (
            DELETE FROM text_tracks
            WHERE subtitle_file_id = ANY($1)
            RETURNING subtitle_file_id, stream_index, corrected_language, corrected_is_forced,
                corrected_is_sdh
        )
        SELECT subtitle_file_id AS "file_id!", stream_index AS "stream_index!",
            corrected_language, corrected_is_forced, corrected_is_sdh
        FROM former
        WHERE subtitle_file_id = ANY($2)
            AND num_nonnulls(corrected_language, corrected_is_forced, corrected_is_sdh) > 0
        "#,
        &read_subtitle_file_ids,
        &same_version_ids,
    )
    .with_operation("DELETE", "text_tracks")
    .fetch_all(&mut *transaction)
    .await
    .context("failed to delete the former Text Tracks of the Subtitle Files")?;
    insert_text_tracks(transaction, &text_tracks, corrections).await?;

    Ok(removed.rows_affected())
}

/// A Text Track to insert, with the ID of its Media File, and of its Subtitle File when it's in one.
type TextTrackToInsert<'a> = (Uuid, Option<Uuid>, &'a TextTrack);

/// Inserts the Text Tracks, with the Track Corrections of the former tracks at their places, but for
/// the details that their file now says too.
async fn insert_text_tracks(
    transaction: &mut Transaction,
    tracks: &[TextTrackToInsert<'_>],
    former_corrections: Vec<FormerTextTrack>,
) -> anyhow::Result<()> {
    let corrections_by_place: HashMap<TrackPlace, FormerTextTrack> = former_corrections
        .into_iter()
        .map(|former| ((former.file_id, former.stream_index), former))
        .collect();

    let mut media_file_ids = Vec::with_capacity(tracks.len());
    let mut subtitle_file_ids = Vec::with_capacity(tracks.len());
    let mut stream_indexes = Vec::with_capacity(tracks.len());
    let mut codecs = Vec::with_capacity(tracks.len());
    let mut languages = Vec::with_capacity(tracks.len());
    let mut titles = Vec::with_capacity(tracks.len());
    let mut defaults = Vec::with_capacity(tracks.len());
    let mut forced = Vec::with_capacity(tracks.len());
    let mut sdh = Vec::with_capacity(tracks.len());
    let mut corrected_languages = Vec::with_capacity(tracks.len());
    let mut corrected_forced = Vec::with_capacity(tracks.len());
    let mut corrected_sdh = Vec::with_capacity(tracks.len());
    for (media_file_id, subtitle_file_id, track) in tracks {
        media_file_ids.push(*media_file_id);
        subtitle_file_ids.push(*subtitle_file_id);
        stream_indexes.push(track.stream_index);
        codecs.push(track.codec.as_str());
        languages.push(track.language.as_deref());
        titles.push(track.title.as_deref());
        defaults.push(track.is_default);
        forced.push(track.is_forced);
        sdh.push(track.is_sdh);

        let file_id = subtitle_file_id.unwrap_or(*media_file_id);
        let correction = corrections_by_place.get(&(file_id, track.stream_index));
        corrected_languages.push(correction.and_then(|it| it.corrected_language.as_deref()));
        corrected_forced.push(correction.and_then(|it| it.corrected_is_forced));
        corrected_sdh.push(correction.and_then(|it| it.corrected_is_sdh));
    }

    sqlx::query!(
        r#"
        INSERT INTO text_tracks (
            media_file_id, subtitle_file_id, stream_index, codec, language, title, is_default,
            is_forced, is_sdh, corrected_language, corrected_is_forced, corrected_is_sdh
        )
        SELECT media_file_id, subtitle_file_id, stream_index, codec, language, title, is_default,
            is_forced, is_sdh, nullif(corrected_language, language),
            nullif(corrected_is_forced, is_forced), nullif(corrected_is_sdh, is_sdh)
        FROM UNNEST(
            $1::uuid[], $2::uuid[], $3::integer[], $4::text[], $5::text[], $6::text[],
            $7::boolean[], $8::boolean[], $9::boolean[], $10::text[], $11::boolean[],
            $12::boolean[]
        ) AS track (
            media_file_id, subtitle_file_id, stream_index, codec, language, title, is_default,
            is_forced, is_sdh, corrected_language, corrected_is_forced, corrected_is_sdh
        )
        "#,
        &media_file_ids,
        &subtitle_file_ids as &[Option<Uuid>],
        &stream_indexes,
        &codecs as &[&str],
        &languages as &[Option<&str>],
        &titles as &[Option<&str>],
        &defaults,
        &forced,
        &sdh,
        &corrected_languages as &[Option<&str>],
        &corrected_forced as &[Option<bool>],
        &corrected_sdh as &[Option<bool>],
    )
    .with_operation("INSERT", "text_tracks")
    .execute(&mut *transaction)
    .await
    .context("failed to save the Text Tracks")?;

    Ok(())
}

/// Returns the version of every video in the Library, the last imported first.
pub async fn list_video_versions(db: &Pool) -> anyhow::Result<Vec<VideoVersion>> {
    let rows = sqlx::query!(
        r#"
        SELECT id AS "id: MediaFileId", size, modified_at
        FROM media_files
        -- An ebook has no duration
        WHERE duration IS NOT NULL
        ORDER BY id DESC
        "#,
    )
    .with_operation("SELECT", "media_files")
    .fetch_all(db)
    .await
    .context("failed to list the Library's videos")?;

    Ok(rows
        .into_iter()
        .map(|row| VideoVersion {
            media_file_id: row.id,
            size: row.size,
            modified_at: row.modified_at.to_jiff(),
        })
        .collect())
}

/// Returns the version of the Media File's video, or None when there's no such Media File, or when
/// it's an ebook.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn get_video_version(
    db: &Pool,
    media_file_id: MediaFileId,
) -> anyhow::Result<Option<VideoVersion>> {
    let row = sqlx::query!(
        r#"
        SELECT size, modified_at
        FROM media_files
        -- An ebook has no duration
        WHERE id = $1 AND duration IS NOT NULL
        "#,
        media_file_id as MediaFileId,
    )
    .with_operation("SELECT", "media_files")
    .fetch_optional(db)
    .await
    .context("failed to read the version of the Media File's video")?;

    Ok(row.map(|row| VideoVersion {
        media_file_id,
        size: row.size,
        modified_at: row.modified_at.to_jiff(),
    }))
}

/// Returns the Media File's saved video, with its path on disk, Keyframes and tracks, or None when
/// there's no such Media File, when it's an ebook or when it has no Video Track.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn get_video(
    db: &Pool,
    media_file_id: MediaFileId,
) -> anyhow::Result<Option<SavedVideo>> {
    let mut snapshot = db::begin_snapshot(db).await?;
    let video = get_video_in(&mut snapshot, media_file_id).await?;
    snapshot
        .commit()
        .await
        .context("failed to end the snapshot of the Media File's video")?;
    Ok(video)
}

/// Does what `get_video` does, in the caller's snapshot.
pub async fn get_video_in(
    snapshot: &mut Transaction,
    media_file_id: MediaFileId,
) -> anyhow::Result<Option<SavedVideo>> {
    let file = sqlx::query!(
        r#"
        SELECT f.source_id, f.path, f.size, f.modified_at,
            extract(epoch FROM f.duration)::double precision AS "duration!",
            f.bit_rate AS "bit_rate!", f.keyframe_times AS "keyframe_times!",
            f.keyframe_bytes AS "keyframe_bytes!", content.id AS "content_id?: ContentId",
            content.original_language
        FROM media_files f
        -- The Content of its first Part, as a file holds Parts of one Content
        LEFT JOIN LATERAL (
            SELECT c.id, c.original_language
            FROM media_file_parts fp
            JOIN media_parts p ON p.id = fp.media_part_id
            JOIN media m ON m.id = p.media_id
            JOIN contents c ON c.id = m.content_id
            WHERE fp.media_file_id = f.id
            ORDER BY p.number, p.id
            LIMIT 1
        ) content ON true
        WHERE f.id = $1 AND f.duration IS NOT NULL
        "#,
        media_file_id as MediaFileId,
    )
    .with_operation("SELECT", "media_files")
    .fetch_optional(&mut *snapshot)
    .await
    .context("failed to read the Media File's video")?;

    let Some(file) = file else {
        return Ok(None);
    };
    let Some(source) = sources::get_in(&mut *snapshot, file.source_id).await? else {
        return Ok(None);
    };
    let video_tracks = read_video_tracks(&mut *snapshot, media_file_id).await?;
    let Some(video_track) = tracks::default_video_track(&video_tracks).cloned() else {
        return Ok(None);
    };
    let audio_tracks = read_audio_tracks(&mut *snapshot, media_file_id).await?;
    let folder = Path::new(source.folder());
    let video_path = folder.join(file.path);
    let text_tracks = read_text_tracks(snapshot, media_file_id, folder, &video_path).await?;

    let keyframes = file
        .keyframe_times
        .into_iter()
        .zip(file.keyframe_bytes)
        .map(|(time, bytes)| {
            Ok(Keyframe {
                time: Duration::try_from_secs_f64(time)
                    .context("a Keyframe's time doesn't fit a Duration")?,
                bytes: u64::try_from(bytes).context("a Keyframe's byte count can't be negative")?,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;

    Ok(Some(SavedVideo {
        version: VideoVersion {
            media_file_id,
            size: file.size,
            modified_at: file.modified_at.to_jiff(),
        },
        path: video_path,
        duration: Duration::try_from_secs_f64(file.duration)
            .context("a Media File's duration doesn't fit a Duration")?,
        bit_rate: file.bit_rate,
        keyframes,
        video_track,
        audio_tracks,
        text_tracks,
        content_id: file.content_id,
        original_language: file.original_language,
    }))
}

/// Returns the Media File's Video Tracks, in the order its file holds them.
async fn read_video_tracks(
    transaction: &mut Transaction,
    media_file_id: MediaFileId,
) -> anyhow::Result<Vec<SavedVideoTrack>> {
    let rows = sqlx::query!(
        r#"
        SELECT id, stream_index, codec, profile, level, width, height, frame_rate, bit_rate,
            bit_depth, hdr_format, is_default
        FROM video_tracks
        WHERE media_file_id = $1
        ORDER BY stream_index
        "#,
        media_file_id as MediaFileId,
    )
    .with_operation("SELECT", "video_tracks")
    .fetch_all(&mut *transaction)
    .await
    .context("failed to read a Media File's Video Tracks")?;

    Ok(rows
        .into_iter()
        .map(|row| SavedVideoTrack {
            id: row.id,
            track: VideoTrack {
                stream_index: row.stream_index,
                codec: row.codec,
                profile: row.profile,
                level: row.level,
                width: row.width,
                height: row.height,
                frame_rate: row.frame_rate,
                bit_rate: row.bit_rate,
                bit_depth: row.bit_depth,
                hdr_format: row.hdr_format,
                is_default: row.is_default,
            },
        })
        .collect())
}

/// Returns the Media File's Audio Tracks, in the order its file holds them, as corrected by hand.
async fn read_audio_tracks(
    transaction: &mut Transaction,
    media_file_id: MediaFileId,
) -> anyhow::Result<Vec<SavedAudioTrack>> {
    let rows = sqlx::query!(
        r#"
        SELECT id, stream_index, codec, coalesce(corrected_language, language) AS language, title,
            channels, is_default, is_commentary, is_audio_description
        FROM audio_tracks
        WHERE media_file_id = $1
        ORDER BY stream_index
        "#,
        media_file_id as MediaFileId,
    )
    .with_operation("SELECT", "audio_tracks")
    .fetch_all(&mut *transaction)
    .await
    .context("failed to read a Media File's Audio Tracks")?;

    Ok(rows
        .into_iter()
        .map(|row| SavedAudioTrack {
            id: row.id,
            track: AudioTrack {
                stream_index: row.stream_index,
                codec: row.codec,
                language: row.language,
                title: row.title,
                channels: row.channels,
                is_default: row.is_default,
                is_commentary: row.is_commentary,
                is_audio_description: row.is_audio_description,
            },
        })
        .collect())
}

/// Returns the Media File's Text Tracks, those in its video first, then those of its Subtitle
/// Files, as corrected by hand, each with the file on disk it lives in: the video, or a Subtitle
/// File under the Source's folder.
async fn read_text_tracks(
    transaction: &mut Transaction,
    media_file_id: MediaFileId,
    folder: &Path,
    video: &Path,
) -> anyhow::Result<Vec<SavedTextTrack>> {
    let rows = sqlx::query!(
        r#"
        SELECT t.id, t.stream_index, t.codec, coalesce(t.corrected_language, t.language) AS language,
            t.title, t.is_default, coalesce(t.corrected_is_forced, t.is_forced) AS "is_forced!",
            coalesce(t.corrected_is_sdh, t.is_sdh) AS "is_sdh!", s.path AS "subtitle_file_path?"
        FROM text_tracks t
        LEFT JOIN subtitle_files s ON s.id = t.subtitle_file_id
        WHERE t.media_file_id = $1
        ORDER BY s.path NULLS FIRST, t.stream_index
        "#,
        media_file_id as MediaFileId,
    )
    .with_operation("SELECT", "text_tracks")
    .fetch_all(&mut *transaction)
    .await
    .context("failed to read a Media File's Text Tracks")?;

    Ok(rows
        .into_iter()
        .map(|row| SavedTextTrack {
            id: row.id,
            path: row
                .subtitle_file_path
                .map_or_else(|| video.to_path_buf(), |path| folder.join(path)),
            track: TextTrack {
                stream_index: row.stream_index,
                codec: row.codec,
                language: row.language,
                title: row.title,
                is_default: row.is_default,
                is_forced: row.is_forced,
                is_sdh: row.is_sdh,
            },
        })
        .collect())
}
