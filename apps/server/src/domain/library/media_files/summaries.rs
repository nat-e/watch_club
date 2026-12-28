//! What tells a video from the other copies of its Media, such as one in 4K from one in 1080p.

use std::collections::HashMap;

use anyhow::Context;
use sqlx_otel::QueryAnnotateExt;

use super::MediaFileId;
use crate::{
    db::Transaction,
    domain::{library::tracks::Definition, sources::SourceId},
    utils::filesystem::file_name,
};

/// What tells a video from another copy of the same Media.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoSummary {
    pub source_id: SourceId,
    /// Without its folders
    pub file_name: String,
    /// In bytes
    pub size: i64,
    /// The whole file's, in bits per second
    pub bit_rate: i64,
    /// Its Default Video Track's
    pub definition: Definition,
    /// Whether its Default Video Track is in any HDR format, such as HDR10 or Dolby Vision
    pub is_hdr: bool,
    /// Each once, in the file's order, as BCP 47 tags, without commentaries and audio descriptions
    pub audio_languages: Vec<String>,
}

impl VideoSummary {
    /// Returns its rank among the copies of its Media, the best one's being the highest: by
    /// Definition, then HDR, then bit rate.
    pub fn quality_rank(&self) -> (Definition, bool, i64) {
        (self.definition, self.is_hdr, self.bit_rate)
    }
}

/// Returns the summary of each of these Media Files that is a video, in the caller's snapshot.
#[tracing::instrument(skip_all, fields(media_files.count = media_file_ids.len()))]
pub async fn list_video_summaries(
    transaction: &mut Transaction,
    media_file_ids: &[MediaFileId],
) -> anyhow::Result<HashMap<MediaFileId, VideoSummary>> {
    if media_file_ids.is_empty() {
        return Ok(HashMap::new());
    }

    let rows = sqlx::query!(
        r#"
        SELECT f.id AS "id: MediaFileId", f.source_id, f.path, f.size, f.bit_rate AS "bit_rate!",
            v.width, v.height, v.hdr_format IS NOT NULL AS "is_hdr!",
            ARRAY(
                SELECT spoken.language
                FROM audio_tracks a
                CROSS JOIN LATERAL (SELECT coalesce(a.corrected_language, a.language)) spoken (language)
                WHERE a.media_file_id = f.id AND spoken.language IS NOT NULL
                    AND NOT a.is_commentary AND NOT a.is_audio_description
                GROUP BY spoken.language
                ORDER BY min(a.stream_index)
            ) AS "audio_languages!"
        FROM media_files f
        -- The Default Video Track, as `tracks::default_video_track` picks it
        CROSS JOIN LATERAL (
            SELECT width, height, hdr_format
            FROM video_tracks
            WHERE media_file_id = f.id
            ORDER BY is_default DESC, stream_index
            LIMIT 1
        ) v
        WHERE f.id = ANY($1) AND f.duration IS NOT NULL
        "#,
        media_file_ids as &[MediaFileId],
    )
    .with_operation("SELECT", "media_files")
    .fetch_all(&mut *transaction)
    .await
    .context("failed to read the summaries of videos")?;

    Ok(rows
        .into_iter()
        .map(|row| {
            let summary = VideoSummary {
                source_id: row.source_id,
                file_name: file_name(&row.path).to_owned(),
                size: row.size,
                bit_rate: row.bit_rate,
                definition: Definition::of_size(row.width, row.height),
                is_hdr: row.is_hdr,
                audio_languages: row.audio_languages,
            };
            (row.id, summary)
        })
        .collect())
}
