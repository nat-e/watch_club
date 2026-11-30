//! Media Files: the files that Sources bring, with the Parts of Media they hold and their Subtitle
//! Files, as their last Media Import saved them.
//!
//! A Media Import saves them in batches: each statement takes a whole batch with `UNNEST`, so a
//! Library of thousands of files costs a few statements per batch rather than a few per file.

use std::{
    collections::{HashMap, HashSet},
    fs::Metadata,
    os::unix::fs::MetadataExt,
    time::SystemTime,
};

use anyhow::Context;
use jiff::Timestamp;
use jiff_sqlx::ToSqlx;
use sqlx_otel::QueryAnnotateExt;
use uuid::Uuid;

use crate::{
    db::{Pool, Transaction},
    domain::{contents::MediaId, sources::SourceId},
};

/// The size and times of a file, which tell whether it changed since its last import.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileStamp {
    pub size: i64,
    /// Its modification time, mtime: when its content was last written, which apps can set to any
    /// date
    pub modified_at: Timestamp,
    /// Its change time, ctime: when its content or details, such as its name, last changed, which
    /// only the system sets
    pub changed_at: Timestamp,
}

impl FileStamp {
    /// Returns what the file's details say of it, with its times as Postgres keeps them, to the
    /// microsecond, so that a saved `FileStamp` and a file that didn't change compare equal.
    pub fn from_metadata(metadata: &Metadata) -> Self {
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

/// A subtitle file next to a video, as the disk has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubtitleFile {
    /// Relative to the Source's folder, like its video's
    pub path: String,
    pub stamp: FileStamp,
}

/// A Media File as the last import saved it, with what the disk said of it then.
#[derive(Debug)]
pub struct SavedMediaFile {
    pub stamp: FileStamp,
    /// The `FileStamp` of each of its Subtitle Files, by path
    pub subtitle_files: HashMap<String, FileStamp>,
}

/// What saving a Media File does to the Parts it holds: keeps them, as when only its Subtitle
/// Files changed, links it to the first Part of the Media, or leaves it Unmatched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchUpdate {
    Keep,
    Matched(MediaId),
    Unmatched,
}

/// A file to save as a Media File, with what the disk says of it and what it holds.
#[derive(Debug)]
pub struct MediaFileToSave {
    /// Relative to the Source's folder
    pub path: String,
    pub stamp: FileStamp,
    /// Every subtitle file next to it, as the disk has them now
    pub subtitle_files: Vec<SubtitleFile>,
    pub match_update: MatchUpdate,
}

/// What deleting Media Files took away, which an import logs.
#[derive(Clone, Copy, Debug, Default)]
pub struct RemovedCounts {
    pub media_files: u64,
    pub subtitle_files: u64,
}

/// What saving a batch of files wrote, which an import logs.
#[derive(Clone, Copy, Debug, Default)]
pub struct SavedCounts {
    pub subtitle_files_saved: u64,
    pub subtitle_files_removed: u64,
}

impl SavedCounts {
    /// Adds what another batch wrote.
    pub fn add(&mut self, other: Self) {
        self.subtitle_files_saved += other.subtitle_files_saved;
        self.subtitle_files_removed += other.subtitle_files_removed;
    }
}

/// Returns the Source's Media Files by path, with their `FileStamp` and their Subtitle Files'.
#[tracing::instrument(skip_all, fields(source.id = %source_id))]
pub async fn list_saved(
    db: &Pool,
    source_id: SourceId,
) -> anyhow::Result<HashMap<String, SavedMediaFile>> {
    let files = sqlx::query!(
        "SELECT id, path, size, modified_at, changed_at FROM media_files WHERE source_id = $1",
        source_id as SourceId,
    )
    .with_operation("SELECT", "media_files")
    .fetch_all(db)
    .await
    .context("failed to list the Source's Media Files")?;

    let subtitle_files = sqlx::query!(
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

    let mut subtitle_files_by_file: HashMap<Uuid, HashMap<String, FileStamp>> = HashMap::new();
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

    Ok(files
        .into_iter()
        .map(|file| {
            let saved = SavedMediaFile {
                stamp: FileStamp {
                    size: file.size,
                    modified_at: file.modified_at.to_jiff(),
                    changed_at: file.changed_at.to_jiff(),
                },
                subtitle_files: subtitle_files_by_file.remove(&file.id).unwrap_or_default(),
            };
            (file.path, saved)
        })
        .collect())
}

/// Deletes the Source's Media Files at the paths, with their Subtitle Files, and returns how many
/// of each went. Their Parts stay, as other Sources' files can hold them.
#[tracing::instrument(skip_all, fields(source.id = %source_id))]
pub async fn delete(
    db: &Pool,
    source_id: SourceId,
    paths: &[String],
) -> anyhow::Result<RemovedCounts> {
    let deleted = sqlx::query!(
        r#"
        WITH gone AS (
            DELETE FROM media_files
            WHERE source_id = $1 AND path = ANY($2)
            RETURNING id
        )
        SELECT (SELECT count(*) FROM gone) AS "media_files!",
            -- The Subtitle Files the delete takes with it: its cascade only runs once the
            -- statement ends, so they're still there to count
            (SELECT count(*) FROM subtitle_files WHERE media_file_id IN (SELECT id FROM gone))
                AS "subtitle_files!"
        "#,
        source_id as SourceId,
        paths,
    )
    .with_operation("DELETE", "media_files")
    .fetch_one(db)
    .await
    .context("failed to delete the Source's Media Files")?;

    Ok(RemovedCounts {
        media_files: u64::try_from(deleted.media_files).unwrap_or(0),
        subtitle_files: u64::try_from(deleted.subtitle_files).unwrap_or(0),
    })
}

/// Saves a batch of the Source's files as Media Files with their Subtitle Files, and updates the
/// Parts each holds as its `MatchUpdate` says, in one transaction.
///
/// The files come in path order, so that two imports of the same Source lock rows in the same
/// order and never deadlock.
#[tracing::instrument(skip_all, fields(source.id = %source_id, media_files.count = files.len()))]
pub async fn save(
    db: &Pool,
    source_id: SourceId,
    files: &[MediaFileToSave],
) -> anyhow::Result<SavedCounts> {
    let mut transaction = db.begin().await.context("failed to start a transaction")?;

    let file_ids = save_files(&mut transaction, source_id, files).await?;
    save_parts(&mut transaction, files, &file_ids).await?;
    let counts = save_subtitle_files(&mut transaction, files, &file_ids).await?;

    transaction
        .commit()
        .await
        .context("failed to save the Media Files")?;
    Ok(counts)
}

/// Inserts or updates the batch's Media Files with their `FileStamp`, and returns their IDs by
/// path.
async fn save_files(
    transaction: &mut Transaction,
    source_id: SourceId,
    files: &[MediaFileToSave],
) -> anyhow::Result<HashMap<String, Uuid>> {
    let paths: Vec<_> = files.iter().map(|file| file.path.as_str()).collect();
    let sizes: Vec<_> = files.iter().map(|file| file.stamp.size).collect();
    let modified_at: Vec<_> = files
        .iter()
        .map(|file| file.stamp.modified_at.to_sqlx())
        .collect();
    let changed_at: Vec<_> = files
        .iter()
        .map(|file| file.stamp.changed_at.to_sqlx())
        .collect();

    let saved = sqlx::query!(
        r#"
        WITH listed AS (
            SELECT *
            FROM UNNEST($2::text[], $3::bigint[], $4::timestamptz[], $5::timestamptz[])
                AS listed (path, size, modified_at, changed_at)
        )
        INSERT INTO media_files (source_id, path, size, modified_at, changed_at)
        SELECT $1, path, size, modified_at, changed_at
        FROM listed
        ON CONFLICT (source_id, path) DO UPDATE
        SET size = EXCLUDED.size,
            modified_at = EXCLUDED.modified_at,
            changed_at = EXCLUDED.changed_at
        RETURNING id, path
        "#,
        source_id as SourceId,
        &paths as &[&str],
        &sizes,
        &modified_at as &[jiff_sqlx::Timestamp],
        &changed_at as &[jiff_sqlx::Timestamp],
    )
    .with_operation("INSERT", "media_files")
    .fetch_all(&mut *transaction)
    .await
    .context("failed to save the Media Files")?;

    Ok(saved.into_iter().map(|row| (row.path, row.id)).collect())
}

/// Gives the matched files their Movie's first Part, and the Unmatched ones none. The files that
/// keep their match, whose Subtitle Files alone changed, stay as they are.
async fn save_parts(
    transaction: &mut Transaction,
    files: &[MediaFileToSave],
    file_ids: &HashMap<String, Uuid>,
) -> anyhow::Result<()> {
    let mut matched_file_ids = Vec::with_capacity(files.len());
    let mut matched_media_ids = Vec::with_capacity(files.len());
    let mut updated_file_ids = Vec::with_capacity(files.len());
    for file in files {
        let Some(&file_id) = file_ids.get(&file.path) else {
            continue;
        };
        match file.match_update {
            MatchUpdate::Keep => continue,
            MatchUpdate::Matched(media_id) => {
                matched_file_ids.push(file_id);
                matched_media_ids.push(media_id);
            }
            MatchUpdate::Unmatched => {}
        }
        updated_file_ids.push(file_id);
    }
    if updated_file_ids.is_empty() {
        return Ok(());
    }

    // The Media the files matched, each named once however many files hold it
    let media_ids: Vec<MediaId> = matched_media_ids
        .iter()
        .copied()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();

    // Two Sources can bring the same Movie, so their imports must take the Media in one order,
    // here by ID, or they deadlock. The lock holds them until the transaction ends, so a Media
    // deleted meanwhile is left out of everything below and its files stay Unmatched
    let locked_media_ids = sqlx::query_scalar!(
        "SELECT id FROM media WHERE id = ANY($1) ORDER BY id FOR KEY SHARE",
        &media_ids as &[MediaId],
    )
    .with_operation("SELECT", "media")
    .fetch_all(&mut *transaction)
    .await
    .context("failed to lock the Media the files hold")?;

    // A Media the files find for the first time has no Part yet
    sqlx::query!(
        r#"
        INSERT INTO media_parts (media_id, number)
        SELECT media_id, 1
        FROM UNNEST($1::uuid[]) AS locked (media_id)
        ORDER BY media_id
        ON CONFLICT (media_id, number) DO NOTHING
        "#,
        &locked_media_ids as &[MediaId],
    )
    .with_operation("INSERT", "media_parts")
    .execute(&mut *transaction)
    .await
    .context("failed to save the Parts of the Media the files hold")?;

    sqlx::query!(
        "DELETE FROM media_file_parts WHERE media_file_id = ANY($1)",
        &updated_file_ids,
    )
    .with_operation("DELETE", "media_file_parts")
    .execute(&mut *transaction)
    .await
    .context("failed to delete the former Parts of the Media Files")?;

    // A Media gone before the lock has no Part, which leaves its file Unmatched
    sqlx::query!(
        r#"
        INSERT INTO media_file_parts (media_file_id, media_part_id)
        SELECT matched.media_file_id, part.id
        FROM UNNEST($1::uuid[], $2::uuid[]) AS matched (media_file_id, media_id)
        JOIN media_parts part ON part.media_id = matched.media_id AND part.number = 1
        "#,
        &matched_file_ids,
        &matched_media_ids as &[MediaId],
    )
    .with_operation("INSERT", "media_file_parts")
    .execute(&mut *transaction)
    .await
    .context("failed to save the Parts the Media Files hold")?;

    Ok(())
}

/// Inserts or updates the Subtitle Files of the batch's files, keeping their IDs, and deletes
/// those that are gone from their folder.
async fn save_subtitle_files(
    transaction: &mut Transaction,
    files: &[MediaFileToSave],
    file_ids: &HashMap<String, Uuid>,
) -> anyhow::Result<SavedCounts> {
    let mut saved_file_ids = Vec::with_capacity(files.len());
    let mut media_file_ids = Vec::new();
    let mut paths = Vec::new();
    let mut sizes = Vec::new();
    let mut modified_at = Vec::new();
    let mut changed_at = Vec::new();
    for file in files {
        let Some(&file_id) = file_ids.get(&file.path) else {
            continue;
        };
        saved_file_ids.push(file_id);
        for subtitle_file in &file.subtitle_files {
            media_file_ids.push(file_id);
            paths.push(subtitle_file.path.as_str());
            sizes.push(subtitle_file.stamp.size);
            modified_at.push(subtitle_file.stamp.modified_at.to_sqlx());
            changed_at.push(subtitle_file.stamp.changed_at.to_sqlx());
        }
    }

    sqlx::query!(
        r#"
        INSERT INTO subtitle_files (media_file_id, path, size, modified_at, changed_at)
        SELECT *
        FROM UNNEST($1::uuid[], $2::text[], $3::bigint[], $4::timestamptz[], $5::timestamptz[])
        ON CONFLICT (media_file_id, path) DO UPDATE
        SET size = EXCLUDED.size,
            modified_at = EXCLUDED.modified_at,
            changed_at = EXCLUDED.changed_at
        "#,
        &media_file_ids,
        &paths as &[&str],
        &sizes,
        &modified_at as &[jiff_sqlx::Timestamp],
        &changed_at as &[jiff_sqlx::Timestamp],
    )
    .with_operation("INSERT", "subtitle_files")
    .execute(&mut *transaction)
    .await
    .context("failed to save the Subtitle Files")?;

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

    Ok(SavedCounts {
        subtitle_files_saved: u64::try_from(paths.len()).unwrap_or(u64::MAX),
        subtitle_files_removed: removed.rows_affected(),
    })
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
