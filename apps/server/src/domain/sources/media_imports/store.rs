//! How the database stores when each Source's last import was queued and finished.

use anyhow::Context;
use sqlx_otel::QueryAnnotateExt;

use super::{Source, SourceId};
use crate::{
    db::{Pool, Transaction},
    domain::sources::SourceRow,
};

/// The Source an import was asked for, as the transaction that queues the import locked it.
#[derive(Debug)]
pub(super) struct SourceToImport {
    pub source: Source,
    /// Whether an import for the Source already waits or runs
    pub is_importing: bool,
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
