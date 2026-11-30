//! How the database stores Media Files, the Parts they hold and their Subtitle Files, and when
//! each Source's last import was queued and finished.
//!
//! An import writes in batches: each statement takes a whole batch with `UNNEST`, so a Library of
//! thousands of files costs a few statements per batch rather than a few per file.

use std::collections::{HashMap, HashSet};

use anyhow::Context;
use jiff_sqlx::ToSqlx;
use sqlx_otel::QueryAnnotateExt;
use uuid::Uuid;

use super::{
    Source, SourceId,
    disk::{FileStamp, SubtitleFile},
};
use crate::domain::sources::SourceRow;
use crate::{
    db::{Pool, Transaction},
    domain::contents::MediaId,
};

/// The Source an import was asked for, as the transaction that queues the import locked it.
#[derive(Debug)]
pub(super) struct SourceToImport {
    pub source: Source,
    /// Whether an import for the Source already waits or runs
    pub is_importing: bool,
}

/// A Media File as the last import saved it, with what the disk said of it then.
#[derive(Debug)]
pub(super) struct SavedFile {
    pub stamp: FileStamp,
    /// The `FileStamp` of each of its Subtitle Files, by path
    pub subtitle_files: HashMap<String, FileStamp>,
}

/// What saving a Media File does to the Parts it holds: keeps them, as when only its Subtitle
/// Files changed, links it to the first Part of the Media, or leaves it Unmatched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MatchUpdate {
    Keep,
    Matched(MediaId),
    Unmatched,
}

/// A file to save as a Media File, with what the disk says of it and what it holds.
#[derive(Debug)]
pub(super) struct FileToSave {
    /// Relative to the Source's folder
    pub path: String,
    pub stamp: FileStamp,
    /// Every subtitle file next to it, as the disk has them now
    pub subtitle_files: Vec<SubtitleFile>,
    pub match_update: MatchUpdate,
}

/// What removing the Media Files a Source no longer has took away, which an import logs.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct RemovedCounts {
    pub media_files: u64,
    pub subtitle_files: u64,
}

/// What saving a batch of files wrote, which an import logs.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct SavedCounts {
    pub subtitle_files_saved: u64,
    pub subtitle_files_removed: u64,
}

impl SavedCounts {
    /// Adds what another batch wrote.
    pub(super) fn add(&mut self, other: Self) {
        self.subtitle_files_saved += other.subtitle_files_saved;
        self.subtitle_files_removed += other.subtitle_files_removed;
    }
}

/// Returns the Source's Media Files by path, with their `FileStamp` and their Subtitle Files'.
pub(super) async fn list_saved_files(
    db: &Pool,
    source_id: SourceId,
) -> anyhow::Result<HashMap<String, SavedFile>> {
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
            let saved = SavedFile {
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
pub(super) async fn delete_media_files(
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

/// Saves a batch of files as Media Files with their Subtitle Files, and updates the Parts each
/// holds as its `MatchUpdate` says, in one transaction.
///
/// The files come in path order, so that two imports of the same Source lock rows in the same
/// order and never deadlock.
pub(super) async fn save_media_files(
    db: &Pool,
    source_id: SourceId,
    files: &[FileToSave],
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

/// Returns the Source with this ID, with whether an import for it waits or runs, or None when
/// there's no such Source.
///
/// Its row stays locked until the transaction ends, so of two imports asked for at once, the
/// second reads the first's queue time and stands down.
pub(super) async fn lock_source_for_import(
    transaction: &mut Transaction,
    source_id: SourceId,
) -> anyhow::Result<Option<SourceToImport>> {
    let row = sqlx::query!(
        r#"
        SELECT id, source_type, media_type, path, url, quality_profile_id, quality_profile_name,
            root_folder_path, local_root_folder_path,
            -- An import waits or runs when it was queued after the last one finished and less
            -- than an hour ago: an import job stops after 59 minutes, so an older one crashed
            coalesce(
                last_import_queued_at > coalesce(last_import_finished_at, '-infinity')
                    AND last_import_queued_at > clock_timestamp() - interval '1 hour',
                false
            ) AS "is_importing!"
        FROM sources
        WHERE id = $1
        FOR UPDATE
        "#,
        source_id as SourceId,
    )
    .with_operation("SELECT", "sources")
    .fetch_optional(&mut *transaction)
    .await
    .context("failed to find the Source to import")?;

    Ok(row.map(|row| SourceToImport {
        source: SourceRow {
            id: row.id,
            source_type: row.source_type,
            media_type: row.media_type,
            path: row.path,
            url: row.url,
            quality_profile_id: row.quality_profile_id,
            quality_profile_name: row.quality_profile_name,
            root_folder_path: row.root_folder_path,
            local_root_folder_path: row.local_root_folder_path,
        }
        .into_source(),
        is_importing: row.is_importing,
    }))
}

/// Saves that an import for the Source was queued now.
pub(super) async fn set_import_queued(
    transaction: &mut Transaction,
    source_id: SourceId,
) -> anyhow::Result<()> {
    sqlx::query!(
        // The clock's time, not the transaction's start, which an import queued in a long one
        // would date before the last import finished
        "UPDATE sources SET last_import_queued_at = clock_timestamp() WHERE id = $1",
        source_id as SourceId,
    )
    .with_operation("UPDATE", "sources")
    .execute(&mut *transaction)
    .await
    .context("failed to save that an import was queued")?;

    Ok(())
}

/// Saves that the Source's import finished now.
pub(super) async fn set_import_finished(db: &Pool, source_id: SourceId) -> anyhow::Result<()> {
    sqlx::query!(
        "UPDATE sources SET last_import_finished_at = clock_timestamp() WHERE id = $1",
        source_id as SourceId,
    )
    .with_operation("UPDATE", "sources")
    .execute(db)
    .await
    .context("failed to save that an import finished")?;

    Ok(())
}

/// Inserts or updates the batch's Media Files with their `FileStamp`, and returns their IDs by
/// path.
async fn save_files(
    transaction: &mut Transaction,
    source_id: SourceId,
    files: &[FileToSave],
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
    files: &[FileToSave],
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
    files: &[FileToSave],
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
