//! The videos that Users download, as they are on disk: which ones hold a Media, and where they are.

use std::{
    cmp::Reverse,
    collections::HashMap,
    path::{Path, PathBuf},
};

use anyhow::Context;
use serde::Serialize;
use sqlx_otel::QueryAnnotateExt;
use utoipa::ToSchema;

use super::{MediaFileId, VideoSummary, list_video_summaries};
use crate::{
    db::{self, Pool},
    domain::{contents::MediaId, sources},
};

/// A video that Users can download, with what tells it from the others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadableVideo {
    pub media_file_id: MediaFileId,
    /// The Parts of the Media it holds, in order, or none when the Library has only one Part of it
    pub parts: Vec<DownloadPart>,
    pub summary: VideoSummary,
}

/// A Part of a Media that a downloadable video holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct DownloadPart {
    /// Its place among the Parts of its Media, from 1
    pub number: i32,
    /// Such as Prelims, or null when nothing names it
    #[schema(required = true)]
    pub name: Option<String>,
}

/// Returns every video that holds a Part of the Media: none when it isn't in the Library, or is an
/// Ebook. They come by the first Part they hold, then the best ones first: by Definition, HDR and bit
/// rate, then the oldest.
#[tracing::instrument(skip_all, fields(media.id = %media_id))]
pub async fn list_downloadable_videos(
    db: &Pool,
    media_id: MediaId,
) -> anyhow::Result<Vec<DownloadableVideo>> {
    let mut snapshot = db::begin_snapshot(db).await?;
    let held_parts = sqlx::query!(
        r#"
        SELECT f.id AS "media_file_id: MediaFileId", p.number, p.name
        FROM media_parts p
        JOIN media_file_parts fp ON fp.media_part_id = p.id
        JOIN media_files f ON f.id = fp.media_file_id
        -- An ebook has no duration
        WHERE p.media_id = $1 AND f.duration IS NOT NULL
        ORDER BY p.number
        "#,
        media_id as MediaId,
    )
    .with_operation("SELECT", "media_file_parts")
    .fetch_all(&mut snapshot)
    .await
    .context("failed to read the Parts to download")?;

    if held_parts.is_empty() {
        snapshot
            .commit()
            .await
            .context("failed to end the snapshot of a Media without downloads")?;
        return Ok(Vec::new());
    }

    // Sorted by number, so the first and the last are the same Part when there's only one
    let has_several_parts =
        held_parts.first().map(|part| part.number) != held_parts.last().map(|part| part.number);
    let mut parts_by_file: HashMap<MediaFileId, Vec<DownloadPart>> = HashMap::new();
    for part in held_parts {
        let file_parts = parts_by_file.entry(part.media_file_id).or_default();
        if has_several_parts {
            file_parts.push(DownloadPart {
                number: part.number,
                name: part.name,
            });
        }
    }

    let media_file_ids: Vec<MediaFileId> = parts_by_file.keys().copied().collect();
    let mut summaries = list_video_summaries(&mut snapshot, &media_file_ids).await?;
    snapshot
        .commit()
        .await
        .context("failed to end the snapshot of a Media's downloads")?;

    let mut videos: Vec<DownloadableVideo> = parts_by_file
        .into_iter()
        .filter_map(|(media_file_id, parts)| {
            let summary = summaries.remove(&media_file_id)?;
            Some(DownloadableVideo {
                media_file_id,
                parts,
                summary,
            })
        })
        .collect();
    videos.sort_by_key(|video| {
        (
            video.parts.first().map(|part| part.number),
            Reverse(video.summary.quality_rank()),
            video.media_file_id,
        )
    });
    Ok(videos)
}

/// Returns where the Media File's video is on disk, or None when there's no such video.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn get_video_path(
    db: &Pool,
    media_file_id: MediaFileId,
) -> anyhow::Result<Option<PathBuf>> {
    let file = sqlx::query!(
        r#"
        SELECT source_id, path
        FROM media_files
        -- An ebook has no duration
        WHERE id = $1 AND duration IS NOT NULL
        "#,
        media_file_id as MediaFileId,
    )
    .with_operation("SELECT", "media_files")
    .fetch_optional(db)
    .await
    .context("failed to find the video to download")?;
    let Some(file) = file else {
        return Ok(None);
    };

    // The Source can be deleted since, with its Media Files
    let source = sources::get(db, file.source_id).await?;
    Ok(source.map(|source| Path::new(source.folder()).join(file.path)))
}
