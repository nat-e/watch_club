//! The files that Users download, as they are on disk: which ones hold a Media, and where they are.

use std::{
    cmp::Reverse,
    collections::HashMap,
    path::{Path, PathBuf},
};

use anyhow::Context;
use serde::Serialize;
use sqlx_otel::QueryAnnotateExt;
use utoipa::ToSchema;

use super::{MediaFileId, list_video_summaries};
use crate::{
    db::{self, Pool},
    domain::{contents::MediaId, library::tracks::Definition, sources},
    utils::filesystem::file_name,
};

/// A Media File that Users can download, with what tells it from the others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadableFile {
    pub media_file_id: MediaFileId,
    /// The Parts of the Media it holds, in order, or none when the Library has only one Part of it
    pub parts: Vec<DownloadPart>,
    /// Without its folders
    pub file_name: String,
    /// In bytes
    pub size: i64,
    pub details: DownloadDetails,
}

/// What tells a downloadable file from the others that hold the same Media, by what it is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DownloadDetails {
    Video {
        definition: Definition,
        /// In any HDR format, such as HDR10 or Dolby Vision
        is_hdr: bool,
        /// Each once, in the file's order, as BCP 47 tags such as `fr-CA`, without commentaries and
        /// audio descriptions
        audio_languages: Vec<String>,
    },
    Ebook {
        /// Its extension, such as `epub`
        format: String,
    },
}

/// A Part of a Media that a downloadable file holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct DownloadPart {
    /// Its place among the Parts of its Media, from 1
    pub number: i32,
    /// Such as Prelims, or null when nothing names it
    #[schema(required = true)]
    pub name: Option<String>,
}

/// A Media File as the database has it, with the Parts it holds of the Media to download.
struct HeldFile {
    path: String,
    size: i64,
    /// None for a video
    ebook_format: Option<String>,
    parts: Vec<DownloadPart>,
}

/// Returns every Media File that holds a Part of the Media: none when it isn't in the Library. They
/// come by the first Part they hold, then the best videos first: by Definition, HDR and bit rate,
/// then the oldest, as ebooks do.
#[tracing::instrument(skip_all, fields(media.id = %media_id))]
pub async fn list_downloadable_files(
    db: &Pool,
    media_id: MediaId,
) -> anyhow::Result<Vec<DownloadableFile>> {
    let mut snapshot = db::begin_snapshot(db).await?;
    let held_parts = sqlx::query!(
        r#"
        SELECT f.id AS "media_file_id: MediaFileId", f.path, f.size,
            -- An ebook has no duration
            CASE WHEN f.duration IS NULL THEN f.format END AS ebook_format,
            p.number, p.name
        FROM media_parts p
        JOIN media_file_parts fp ON fp.media_part_id = p.id
        JOIN media_files f ON f.id = fp.media_file_id
        WHERE p.media_id = $1
        ORDER BY p.number
        "#,
        media_id as MediaId,
    )
    .with_operation("SELECT", "media_file_parts")
    .fetch_all(&mut snapshot)
    .await
    .context("failed to read the Parts to download")?;

    // Sorted by number, so the first and the last are the same Part when there's only one
    let has_several_parts =
        held_parts.first().map(|part| part.number) != held_parts.last().map(|part| part.number);
    let mut held_files: HashMap<MediaFileId, HeldFile> = HashMap::new();
    for part in held_parts {
        let file = held_files
            .entry(part.media_file_id)
            .or_insert_with(|| HeldFile {
                path: part.path,
                size: part.size,
                ebook_format: part.ebook_format,
                parts: Vec::new(),
            });
        if has_several_parts {
            file.parts.push(DownloadPart {
                number: part.number,
                name: part.name,
            });
        }
    }

    let video_ids: Vec<MediaFileId> = held_files
        .iter()
        .filter(|(_, file)| file.ebook_format.is_none())
        .map(|(id, _)| *id)
        .collect();
    let mut video_summaries = list_video_summaries(&mut snapshot, &video_ids).await?;
    snapshot
        .commit()
        .await
        .context("failed to end the snapshot of a Media's downloads")?;

    let mut ranked_files: Vec<_> = held_files
        .into_iter()
        .filter_map(|(media_file_id, file)| {
            let (quality_rank, details) = if let Some(format) = file.ebook_format {
                (None, DownloadDetails::Ebook { format })
            } else {
                let summary = video_summaries.remove(&media_file_id)?;
                let quality_rank = summary.quality_rank();
                let details = DownloadDetails::Video {
                    definition: summary.definition,
                    is_hdr: summary.is_hdr,
                    audio_languages: summary.audio_languages,
                };
                (Some(quality_rank), details)
            };
            let downloadable_file = DownloadableFile {
                media_file_id,
                parts: file.parts,
                file_name: file_name(&file.path).to_owned(),
                size: file.size,
                details,
            };
            Some((quality_rank, downloadable_file))
        })
        .collect();
    ranked_files.sort_by_key(|(quality_rank, file)| {
        (
            file.parts.first().map(|part| part.number),
            Reverse(*quality_rank),
            file.media_file_id,
        )
    });
    Ok(ranked_files.into_iter().map(|(_, file)| file).collect())
}

/// Returns where the Media File to download is on disk, or None when it holds no Part of a Media: the
/// URL of a download can outlive its match.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn get_file_path(
    db: &Pool,
    media_file_id: MediaFileId,
) -> anyhow::Result<Option<PathBuf>> {
    let file = sqlx::query!(
        r#"
        SELECT f.source_id, f.path
        FROM media_files f
        WHERE f.id = $1
            AND EXISTS (SELECT FROM media_file_parts fp WHERE fp.media_file_id = f.id)
        "#,
        media_file_id as MediaFileId,
    )
    .with_operation("SELECT", "media_files")
    .fetch_optional(db)
    .await
    .context("failed to find the file to download")?;
    let Some(file) = file else {
        return Ok(None);
    };

    // The Source can be deleted since, with its Media Files
    let source = sources::get(db, file.source_id).await?;
    Ok(source.map(|source| Path::new(source.folder()).join(file.path)))
}
