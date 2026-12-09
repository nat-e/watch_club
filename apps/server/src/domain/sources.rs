//! Sources: where WatchClub imports Media Files from. A Filesystem Source is a folder on the
//! server; the others are a Radarr, Sonarr or Sportarr app, which downloads the Content its Source
//! requests. Only the Instance Administrator manages them.
//!
//! This module lists, finds and deletes the Sources of every Source Type. Each type's module,
//! `filesystem` or `servarr`, creates and updates its own, and `servarr` also tests the connection
//! to Radarr, Sonarr and Sportarr apps. The `sources` table has a column for each Source
//! Configuration's setting: each Source Type fills its own, which the table's constraints check.
//!
//! `media_imports` brings the files of the Sources that import into WatchClub.

pub mod filesystem;
pub mod jobs;
pub mod media_imports;
pub mod servarr;

use std::fmt::{self, Display, Formatter};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx_otel::QueryAnnotateExt;
use utoipa::ToSchema;
use uuid::Uuid;

use self::servarr::{QualityProfile, ServarrApp, ServarrConfiguration};
use crate::{
    db::Pool,
    domain::contents::MediaType,
    utils::filesystem::{AbsoluteFolder, extension},
};

/// The extensions of the video files an import brings in, whatever the Source: the three formats
/// WatchClub plays, whose files index their Keyframes. `library`'s `keyframes::Container` reads
/// the index of each of them, and lists the same formats
const VIDEO_EXTENSIONS: &[&str] = &["avi", "mkv", "mp4"];

/// The unique ID of a Source.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(transparent)]
pub struct SourceId(Uuid);

impl Display for SourceId {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// The kind of place WatchClub imports Media Files from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "source_type", rename_all = "snake_case")]
pub enum SourceType {
    Filesystem,
    Radarr,
    Sonarr,
    Sportarr,
}

impl SourceType {
    /// Returns the app that a Source of this type is, or None for a Filesystem Source.
    const fn app(self) -> Option<ServarrApp> {
        match self {
            Self::Filesystem => None,
            Self::Radarr => Some(ServarrApp::Radarr),
            Self::Sonarr => Some(ServarrApp::Sonarr),
            Self::Sportarr => Some(ServarrApp::Sportarr),
        }
    }
}

impl From<ServarrApp> for SourceType {
    fn from(app: ServarrApp) -> Self {
        match app {
            ServarrApp::Radarr => Self::Radarr,
            ServarrApp::Sonarr => Self::Sonarr,
            ServarrApp::Sportarr => Self::Sportarr,
        }
    }
}

/// A Source, with its Source Configuration. Its Source Type and Media Type never change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// A folder on the server, whose files and subfolders' files all have the Media Type
    Filesystem {
        id: SourceId,
        media_type: MediaType,
        path: AbsoluteFolder,
    },
    /// A Radarr, Sonarr or Sportarr app
    Servarr {
        id: SourceId,
        app: ServarrApp,
        configuration: ServarrConfiguration,
    },
}

impl Source {
    pub const fn id(&self) -> SourceId {
        match self {
            Self::Filesystem { id, .. } | Self::Servarr { id, .. } => *id,
        }
    }

    pub fn source_type(&self) -> SourceType {
        match self {
            Self::Filesystem { .. } => SourceType::Filesystem,
            Self::Servarr { app, .. } => (*app).into(),
        }
    }

    /// Returns the Media Type of the files the Source brings: the one a Filesystem Source was
    /// created with, or its app's.
    pub const fn media_type(&self) -> MediaType {
        match self {
            Self::Filesystem { media_type, .. } => *media_type,
            Self::Servarr { app, .. } => app.media_type(),
        }
    }
}

/// What the card of a Source shows of its imports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImportStatus {
    /// Whether an import for the Source waits or runs
    pub is_importing: bool,
    pub file_count: i64,
    pub unmatched_file_count: i64,
}

/// The reason a Source wasn't updated.
#[derive(Debug, thiserror::Error)]
pub enum UpdateSourceError {
    /// There's no Source of the type with the ID, such as one deleted meanwhile
    #[error("no such Source")]
    NotFound,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// The reason a Source wasn't deleted.
#[derive(Debug, thiserror::Error)]
pub enum DeleteSourceError {
    #[error("no such Source")]
    NotFound,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// Returns every Source, oldest first.
#[tracing::instrument(skip_all)]
pub async fn list(db: &Pool) -> anyhow::Result<Vec<Source>> {
    let rows = sqlx::query_as!(
        SourceRow,
        r#"
        SELECT id, source_type, media_type, path, url, quality_profile_id, quality_profile_name,
            root_folder_path, local_root_folder_path
        FROM sources
        ORDER BY inserted_at, id
        "#
    )
    .with_operation("SELECT", "sources")
    .fetch_all(db)
    .await
    .context("failed to list the Sources")?;

    Ok(rows.into_iter().map(SourceRow::into_source).collect())
}

/// Returns every Source, oldest first, with its `ImportStatus`.
#[tracing::instrument(skip_all)]
pub async fn list_with_import_statuses(db: &Pool) -> anyhow::Result<Vec<(Source, ImportStatus)>> {
    let rows = sqlx::query!(
        r#"
        SELECT s.id, s.source_type, s.media_type, s.path, s.url, s.quality_profile_id,
            s.quality_profile_name, s.root_folder_path, s.local_root_folder_path,
            -- An import waits or runs when it was queued after the last one finished and less
            -- than an hour ago: an import job stops after 59 minutes, so an older one crashed
            coalesce(
                s.last_import_queued_at > coalesce(s.last_import_finished_at, '-infinity')
                    AND s.last_import_queued_at > now() - interval '1 hour',
                false
            ) AS "is_importing!",
            files.count AS "file_count!",
            files.unmatched AS "unmatched_file_count!"
        FROM sources s
        CROSS JOIN LATERAL (
            SELECT count(*) AS count,
                count(*) FILTER (
                    WHERE NOT EXISTS (
                        SELECT FROM media_file_parts p WHERE p.media_file_id = f.id
                    )
                ) AS unmatched
            FROM media_files f
            WHERE f.source_id = s.id
        ) files
        ORDER BY s.inserted_at, s.id
        "#
    )
    .with_operation("SELECT", "sources")
    .fetch_all(db)
    .await
    .context("failed to list the Sources with their imports")?;

    Ok(rows
        .into_iter()
        .map(|row| {
            let source = SourceRow {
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
            .into_source();
            let status = ImportStatus {
                is_importing: row.is_importing,
                file_count: row.file_count,
                unmatched_file_count: row.unmatched_file_count,
            };
            (source, status)
        })
        .collect())
}

/// Returns the Source with this ID, or None when there's none.
#[tracing::instrument(skip_all, fields(source.id = %id))]
pub async fn get(db: &Pool, id: SourceId) -> anyhow::Result<Option<Source>> {
    let row = sqlx::query_as!(
        SourceRow,
        r#"
        SELECT id, source_type, media_type, path, url, quality_profile_id, quality_profile_name,
            root_folder_path, local_root_folder_path
        FROM sources
        WHERE id = $1
        "#,
        id as SourceId,
    )
    .with_operation("SELECT", "sources")
    .fetch_optional(db)
    .await
    .context("failed to find the Source")?;

    Ok(row.map(SourceRow::into_source))
}

/// Deletes the Source. Its files stay on disk.
#[tracing::instrument(skip_all, fields(source.id = %id))]
pub async fn delete(db: &Pool, id: SourceId) -> Result<(), DeleteSourceError> {
    let deleted = sqlx::query!("DELETE FROM sources WHERE id = $1", id as SourceId)
        .with_operation("DELETE", "sources")
        .execute(db)
        .await
        .context("failed to delete the Source")?;

    if deleted.rows_affected() == 0 {
        return Err(DeleteSourceError::NotFound);
    }
    Ok(())
}

/// Returns whether the file is a video an import brings in, from its name.
fn is_video(file_name: &str) -> bool {
    extension(file_name).is_some_and(|extension| VIDEO_EXTENSIONS.contains(&extension.as_str()))
}

/// A row of the `sources` table, where each Source Type fills its own columns.
struct SourceRow {
    id: SourceId,
    source_type: SourceType,
    media_type: MediaType,
    path: Option<AbsoluteFolder>,
    url: Option<String>,
    quality_profile_id: Option<i32>,
    quality_profile_name: Option<String>,
    root_folder_path: Option<String>,
    local_root_folder_path: Option<AbsoluteFolder>,
}

impl SourceRow {
    /// Returns the Source the row stores, whose Source Type's columns the constraints filled.
    fn into_source(self) -> Source {
        const FILLED: &str = "the Source Type's constraint fills it";

        match self.source_type.app() {
            None => Source::Filesystem {
                id: self.id,
                media_type: self.media_type,
                path: self.path.expect(FILLED),
            },
            Some(app) => Source::Servarr {
                id: self.id,
                app,
                configuration: ServarrConfiguration {
                    url: self
                        .url
                        .expect(FILLED)
                        .parse()
                        .expect("the sources table has only URLs that `ApiUrl` parsed"),
                    quality_profile: QualityProfile {
                        id: self.quality_profile_id.expect(FILLED),
                        name: self.quality_profile_name.expect(FILLED),
                    },
                    root_folder_path: self.root_folder_path.expect(FILLED),
                    local_root_folder_path: self.local_root_folder_path,
                },
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brings_in_videos_but_not_other_files() {
        assert!(is_video("The Matrix.mkv"));
        assert!(is_video("The Matrix.MP4"));
        assert!(is_video("The Matrix.avi"));
        // Formats WatchClub doesn't play
        assert!(!is_video("The Matrix.mov"));
        assert!(!is_video("The Matrix.webm"));
        assert!(!is_video("The Matrix.ts"));
        assert!(!is_video("The Matrix.nfo"));
        assert!(!is_video("The Matrix.en.srt"));
        assert!(!is_video("The Matrix"));
    }
}
