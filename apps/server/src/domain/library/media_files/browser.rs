//! The Media Browser: the Instance Administrator looks through every Media File, Unmatched ones
//! included, 20 at a time, and matches one by hand or removes one.
//!
//! A page takes a few queries, whatever its size: one counts the files that match, one reads the
//! page, and one per kind reads its files' Parts and tracks. A match by hand only replaces the
//! file's Parts, which imports keep, as they only match new files. Removing a Media File leaves its
//! file on disk: the next import of its Source brings it back as a new file, and matches it again.

use std::{
    collections::{BTreeSet, HashMap},
    num::NonZeroU32,
};

use anyhow::Context;
use jiff::{Timestamp, civil::Date};
use serde::{Deserialize, Serialize};
use sqlx::types::Json;
use sqlx_otel::QueryAnnotateExt;
use tracing::Level;
use utoipa::ToSchema;

use super::{MediaFileId, store};
use crate::{
    db::Pool,
    domain::{
        accounts::preferences::Locale,
        contents::{
            ContentId, ExternalContentId, Image, MediaId, MediaType, matching::MatchedPart,
        },
        library::tracks::{AudioTrack, TextTrack, VideoTrack},
        sources::SourceId,
    },
};

/// The most Media Files a page holds
const PAGE_SIZE: u32 = 20;

/// What the Media Browser lists: the Media Files that match every filter, in the sort's order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaFileQuery {
    /// Keeps the files whose path has every word, in any order and any case. Blank keeps them all
    pub search: String,
    /// Keeps the Source's files
    pub source_id: Option<SourceId>,
    /// Keeps the Unmatched files
    pub only_unmatched: bool,
    pub sort: MediaFileSort,
    pub direction: SortDirection,
}

/// The orders the Media Browser lists Media Files in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MediaFileSort {
    /// When an import first brought the file in
    #[default]
    Added,
    /// Its Content's title in the Locale, or its name when it's Unmatched, case and accents aside,
    /// then its path
    Title,
}

impl MediaFileSort {
    /// Returns the direction it sorts in at first: the newest first for Added, and A to Z for
    /// Title.
    pub const fn first_direction(self) -> SortDirection {
        match self {
            Self::Added => SortDirection::Descending,
            Self::Title => SortDirection::Ascending,
        }
    }
}

/// Which way a sort goes: from the earliest or A, or from the latest or Z.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SortDirection {
    Ascending,
    Descending,
}

/// A page of the Media Browser: 20 Media Files at most.
#[derive(Clone, Debug, PartialEq, Serialize, ToSchema)]
pub struct MediaFilePage {
    pub media_files: Vec<MediaFile>,
    /// From 1: the last page when the one asked for is past it
    pub page: u32,
    /// The most Media Files a page holds
    pub page_size: u32,
    /// The Media Files that match the query
    pub total_count: i64,
    /// The Unmatched ones among the files that match the other filters
    pub unmatched_count: i64,
}

/// A Media File, with what it holds and its tracks.
#[derive(Clone, Debug, PartialEq, Serialize, ToSchema)]
pub struct MediaFile {
    pub id: MediaFileId,
    pub source_id: SourceId,
    /// Its Source's
    pub media_type: MediaType,
    /// Relative to its Source's folder
    pub path: String,
    /// In bytes
    pub size: i64,
    /// ffprobe's name of a video's container, such as `matroska,webm`, or an ebook's extension
    pub format: String,
    /// How long its video plays, or null for an ebook
    #[schema(required = true)]
    pub duration_seconds: Option<f64>,
    /// Its video's, in bits per second, or null for an ebook
    #[schema(required = true)]
    pub bit_rate: Option<i64>,
    /// When an import first brought it in
    #[schema(value_type = String, format = DateTime)]
    pub added_at: Timestamp,
    /// The Content of the Media it holds Parts of, in the Locale, or null when it's Unmatched
    #[schema(required = true)]
    pub content: Option<MediaFileContent>,
    /// In watching order, such as two TV Show Episodes
    pub parts: Vec<HeldPart>,
    pub video_tracks: Vec<VideoTrack>,
    pub audio_tracks: Vec<AudioTrack>,
    /// The video's, then each Subtitle File's
    pub text_tracks: Vec<MediaFileTextTrack>,
}

/// The Content a Media File holds Parts of, with its texts in one Locale.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct MediaFileContent {
    pub id: ContentId,
    #[serde(flatten)]
    pub external_content_id: ExternalContentId,
    pub title: String,
    #[schema(required = true)]
    pub poster: Option<Image>,
    /// The day it came out, first aired or takes place
    #[schema(value_type = Option<String>, format = Date, required = true)]
    pub release_date: Option<Date>,
}

/// A Part of a Media that a Media File holds, with its Media's numbers and title.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct HeldPart {
    pub media_id: MediaId,
    /// The group its Media is in, such as a TV Show Episode's season
    #[schema(required = true)]
    pub group_number: Option<i32>,
    /// Its Media's number in its group, such as a TV Show Episode's
    #[schema(required = true)]
    pub number_in_group: Option<i32>,
    /// Its Media's title in the Locale, such as a TV Show Episode's
    #[schema(required = true)]
    pub title: Option<String>,
    /// From 1, in watching order: 1 for the whole of most Media
    pub number: i32,
    /// Its name from its file's Source, such as Sportarr's Main Card
    #[schema(required = true)]
    pub name: Option<String>,
}

/// A Text Track of a Media File, with the Subtitle File it's in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct MediaFileTextTrack {
    #[serde(flatten)]
    pub track: TextTrack,
    /// The path of its Subtitle File, relative to its Source's folder, or null when it's in the
    /// video
    #[schema(required = true)]
    pub subtitle_file_path: Option<String>,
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

/// Returns a page of the Media Files that match the query, with their texts in the Locale: the last
/// page when this one is past it.
#[tracing::instrument(skip_all, fields(media_files.page = page))]
pub async fn list(
    db: &Pool,
    query: &MediaFileQuery,
    page: NonZeroU32,
    locale: Locale,
) -> anyhow::Result<MediaFilePage> {
    let words: Vec<&str> = query.search.split_whitespace().collect();

    // Both counts at once, as the Unmatched filter is the only one they don't share
    let counts = sqlx::query!(
        r#"
        SELECT count(*) AS "total!",
            count(*) FILTER (
                WHERE NOT EXISTS (SELECT FROM media_file_parts p WHERE p.media_file_id = f.id)
            ) AS "unmatched!"
        FROM media_files f
        WHERE ($1::uuid IS NULL OR f.source_id = $1)
            AND NOT EXISTS (
                SELECT FROM unnest($2::text[]) AS word
                WHERE strpos(lower(f.path), lower(word)) = 0
            )
        "#,
        query.source_id as Option<SourceId>,
        &words as &[&str],
    )
    .with_operation("SELECT", "media_files")
    .fetch_one(db)
    .await
    .context("failed to count the Media Files")?;
    let total_count = if query.only_unmatched {
        counts.unmatched
    } else {
        counts.total
    };

    // A count is never negative
    let page_count = u32::try_from(total_count.cast_unsigned().div_ceil(u64::from(PAGE_SIZE)))
        .context("the Media Files' pages don't fit in a u32")?;
    let page = page.get().min(page_count.max(1));
    let media_files = read_page(db, query, &words, page, locale).await?;

    Ok(MediaFilePage {
        media_files,
        page,
        page_size: PAGE_SIZE,
        total_count,
        unmatched_count: counts.unmatched,
    })
}

/// Matches the Media File by hand: it holds the first Part of each Media in place of its Parts, and
/// no Media leaves it Unmatched. A Part that doesn't exist yet, such as a Sports Event's, is
/// created, and a Content that joins the Library gets its date.
#[tracing::instrument(
    skip_all,
    fields(media_file.id = %media_file_id, media.count = media_ids.len()),
)]
pub async fn match_by_hand(
    db: &Pool,
    media_file_id: MediaFileId,
    media_ids: &BTreeSet<MediaId>,
) -> Result<(), MatchByHandError> {
    let media_ids: Vec<MediaId> = media_ids.iter().copied().collect();
    let mut transaction = db.begin().await.context("failed to start a transaction")?;

    // Locks the file's Source, as an import's batch does, so that the match takes its turn with the
    // Source's batches and takes its locks in their order. The file's key share keeps an import
    // from deleting it meanwhile
    let media_type = sqlx::query_scalar!(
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
    .with_operation("SELECT", "media_files")
    .fetch_optional(&mut transaction)
    .await
    .context("failed to lock the Media File's Source")?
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

    sqlx::query!(
        "DELETE FROM media_file_parts WHERE media_file_id = $1",
        media_file_id as MediaFileId,
    )
    .with_operation("DELETE", "media_file_parts")
    .execute(&mut transaction)
    .await
    .context("failed to unlink the Media File from its Parts")?;
    let first_parts: Vec<MatchedPart> = media_ids
        .iter()
        .map(|media_id| MatchedPart {
            media_id: *media_id,
            number: 1,
            name: None,
        })
        .collect();
    let held_parts: Vec<store::FilePart> = first_parts
        .iter()
        .map(|part| (media_file_id.0, part))
        .collect();
    store::save_parts(&mut transaction, &held_parts).await?;

    transaction
        .commit()
        .await
        .context("failed to match the Media File by hand")?;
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
pub async fn remove(db: &Pool, media_file_id: MediaFileId) -> Result<(), RemoveMediaFileError> {
    let deleted = sqlx::query!(
        "DELETE FROM media_files WHERE id = $1",
        media_file_id as MediaFileId,
    )
    .with_operation("DELETE", "media_files")
    .execute(db)
    .await
    .context("failed to delete the Media File")?;
    if deleted.rows_affected() == 0 {
        return Err(RemoveMediaFileError::MediaFileNotFound);
    }

    tracing::event!(
        name: "library.media_file.removed",
        Level::INFO,
        media_file.id = %media_file_id,
        "removed a Media File, whose file stays on disk",
    );
    Ok(())
}

/// Returns the page of the Media Files that match the query, whose paths have every word, with
/// their Parts and tracks.
async fn read_page(
    db: &Pool,
    query: &MediaFileQuery,
    words: &[&str],
    page: u32,
    locale: Locale,
) -> anyhow::Result<Vec<MediaFile>> {
    let offset = i64::from((page - 1) * PAGE_SIZE);

    // A file's Content is that of any Part it holds, as they're all of one Content. Its sort key is
    // that Content's title, or its file's name when it's Unmatched, in Unicode's root collation, as
    // in Browse
    let rows = sqlx::query!(
        r#"
        WITH listed AS (
            SELECT f.id, f.source_id, f.path, f.size, f.format, f.duration, f.bit_rate,
                (
                    SELECT m.content_id
                    FROM media_file_parts fp
                    JOIN media_parts p ON p.id = fp.media_part_id
                    JOIN media m ON m.id = p.media_id
                    WHERE fp.media_file_id = f.id
                    LIMIT 1
                ) AS content_id
            FROM media_files f
            WHERE ($1::uuid IS NULL OR f.source_id = $1)
                AND NOT EXISTS (
                    SELECT FROM unnest($2::text[]) AS word
                    WHERE strpos(lower(f.path), lower(word)) = 0
                )
        ),
        titled AS (
            SELECT listed.*, l.title, l.poster,
                coalesce(l.title, substring(listed.path FROM '[^/]*$')) COLLATE "und-x-icu"
                    AS title_key
            FROM listed
            LEFT JOIN content_localizations l
                ON l.content_id = listed.content_id AND l.locale = $4
            WHERE NOT $3 OR listed.content_id IS NULL
        )
        SELECT f.id AS "id!: MediaFileId", f.source_id AS "source_id!: SourceId",
            s.media_type AS "media_type!", f.path AS "path!", f.size AS "size!",
            f.format AS "format!", extract(epoch FROM f.duration)::float8 AS duration_seconds,
            f.bit_rate, uuid_extract_timestamp(f.id) AS "added_at!",
            c.id AS "content_id?", c.content_type AS "content_type?",
            c.main_external_id AS "main_external_id?", f.title AS "title?",
            f.poster AS "poster?: Json<Image>", c.release_date AS "release_date?"
        FROM titled f
        JOIN sources s ON s.id = f.source_id
        LEFT JOIN contents c ON c.id = f.content_id
        ORDER BY
            CASE WHEN $5 = 'title' AND $6 = 'ascending' THEN f.title_key END,
            CASE WHEN $5 = 'title' AND $6 = 'descending' THEN f.title_key END DESC,
            CASE WHEN $5 = 'title' AND $6 = 'ascending' THEN f.path END,
            CASE WHEN $5 = 'title' AND $6 = 'descending' THEN f.path END DESC,
            CASE WHEN $6 = 'ascending' THEN f.id END,
            f.id DESC
        LIMIT $7 OFFSET $8
        "#,
        query.source_id as Option<SourceId>,
        words as &[&str],
        query.only_unmatched,
        locale as Locale,
        query.sort.as_str(),
        query.direction.as_str(),
        i64::from(PAGE_SIZE),
        offset,
    )
    .with_operation("SELECT", "media_files")
    .fetch_all(db)
    .await
    .context("failed to read a page of the Media Files")?;

    let file_ids: Vec<MediaFileId> = rows.iter().map(|row| row.id).collect();
    let mut parts = read_parts(db, &file_ids, locale).await?;
    let mut tracks = read_tracks(db, &file_ids).await?;

    rows.into_iter()
        .map(|row| {
            let content = match (row.content_id, row.content_type, row.main_external_id) {
                (Some(id), Some(content_type), Some(main_external_id)) => Some(MediaFileContent {
                    id,
                    external_content_id: ExternalContentId::from_saved(
                        content_type,
                        &main_external_id,
                    )?,
                    title: row.title.unwrap_or_default(),
                    poster: row.poster.map(|Json(poster)| poster),
                    release_date: row.release_date.map(jiff_sqlx::Date::to_jiff),
                }),
                _ => None,
            };
            let file_tracks = tracks.remove(&row.id).unwrap_or_default();
            Ok(MediaFile {
                id: row.id,
                source_id: row.source_id,
                media_type: row.media_type,
                path: row.path,
                size: row.size,
                format: row.format,
                duration_seconds: row.duration_seconds,
                bit_rate: row.bit_rate,
                added_at: row.added_at.to_jiff(),
                content,
                parts: parts.remove(&row.id).unwrap_or_default(),
                video_tracks: file_tracks.video,
                audio_tracks: file_tracks.audio,
                text_tracks: file_tracks.text,
            })
        })
        .collect()
}

/// Returns the Parts each of the Media Files holds, in watching order, with their Media's titles in
/// the Locale.
async fn read_parts(
    db: &Pool,
    file_ids: &[MediaFileId],
    locale: Locale,
) -> anyhow::Result<HashMap<MediaFileId, Vec<HeldPart>>> {
    let rows = sqlx::query!(
        r#"
        SELECT fp.media_file_id AS "media_file_id: MediaFileId", m.id AS media_id,
            m.group_number, m.number_in_group, l.title AS "title?", p.number, p.name
        FROM media_file_parts fp
        JOIN media_parts p ON p.id = fp.media_part_id
        JOIN media m ON m.id = p.media_id
        LEFT JOIN media_localizations l ON l.media_id = m.id AND l.locale = $2
        WHERE fp.media_file_id = ANY($1)
        ORDER BY m.group_number, m.number_in_group, p.number
        "#,
        file_ids as &[MediaFileId],
        locale as Locale,
    )
    .with_operation("SELECT", "media_file_parts")
    .fetch_all(db)
    .await
    .context("failed to read the Parts the Media Files hold")?;

    let mut parts: HashMap<MediaFileId, Vec<HeldPart>> = HashMap::new();
    for row in rows {
        parts.entry(row.media_file_id).or_default().push(HeldPart {
            media_id: row.media_id,
            group_number: row.group_number,
            number_in_group: row.number_in_group,
            title: row.title,
            number: row.number,
            name: row.name,
        });
    }
    Ok(parts)
}

/// The tracks of a Media File.
#[derive(Default)]
struct FileTracks {
    video: Vec<VideoTrack>,
    audio: Vec<AudioTrack>,
    text: Vec<MediaFileTextTrack>,
}

/// Returns the Video, Audio and Text Tracks of each of the Media Files, in their order in their
/// files, with the video's Text Tracks before its Subtitle Files'.
async fn read_tracks(
    db: &Pool,
    file_ids: &[MediaFileId],
) -> anyhow::Result<HashMap<MediaFileId, FileTracks>> {
    let mut tracks: HashMap<MediaFileId, FileTracks> = HashMap::new();

    let video_tracks = sqlx::query!(
        r#"
        SELECT media_file_id AS "media_file_id: MediaFileId", stream_index, codec, profile, level,
            width, height, frame_rate, bit_rate, bit_depth, hdr_format, is_default
        FROM video_tracks
        WHERE media_file_id = ANY($1)
        ORDER BY stream_index
        "#,
        file_ids as &[MediaFileId],
    )
    .with_operation("SELECT", "video_tracks")
    .fetch_all(db)
    .await
    .context("failed to read the Video Tracks")?;
    for row in video_tracks {
        tracks
            .entry(row.media_file_id)
            .or_default()
            .video
            .push(VideoTrack {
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
            });
    }

    let audio_tracks = sqlx::query!(
        r#"
        SELECT media_file_id AS "media_file_id: MediaFileId", stream_index, codec, language, title,
            channels, is_default, is_commentary, is_audio_description
        FROM audio_tracks
        WHERE media_file_id = ANY($1)
        ORDER BY stream_index
        "#,
        file_ids as &[MediaFileId],
    )
    .with_operation("SELECT", "audio_tracks")
    .fetch_all(db)
    .await
    .context("failed to read the Audio Tracks")?;
    for row in audio_tracks {
        tracks
            .entry(row.media_file_id)
            .or_default()
            .audio
            .push(AudioTrack {
                stream_index: row.stream_index,
                codec: row.codec,
                language: row.language,
                title: row.title,
                channels: row.channels,
                is_default: row.is_default,
                is_commentary: row.is_commentary,
                is_audio_description: row.is_audio_description,
            });
    }

    let text_tracks = sqlx::query!(
        r#"
        SELECT t.media_file_id AS "media_file_id: MediaFileId", t.stream_index, t.codec,
            t.language, t.title, t.is_default, t.is_forced, t.is_sdh,
            s.path AS "subtitle_file_path?"
        FROM text_tracks t
        LEFT JOIN subtitle_files s ON s.id = t.subtitle_file_id
        WHERE t.media_file_id = ANY($1)
        ORDER BY s.path NULLS FIRST, t.stream_index
        "#,
        file_ids as &[MediaFileId],
    )
    .with_operation("SELECT", "text_tracks")
    .fetch_all(db)
    .await
    .context("failed to read the Text Tracks")?;
    for row in text_tracks {
        tracks
            .entry(row.media_file_id)
            .or_default()
            .text
            .push(MediaFileTextTrack {
                track: TextTrack {
                    stream_index: row.stream_index,
                    codec: row.codec,
                    language: row.language,
                    title: row.title,
                    is_default: row.is_default,
                    is_forced: row.is_forced,
                    is_sdh: row.is_sdh,
                },
                subtitle_file_path: row.subtitle_file_path,
            });
    }

    Ok(tracks)
}

impl MediaFileSort {
    /// Returns its name in the database query.
    const fn as_str(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Title => "title",
        }
    }
}

impl SortDirection {
    /// Returns its name in the database query.
    const fn as_str(self) -> &'static str {
        match self {
            Self::Ascending => "ascending",
            Self::Descending => "descending",
        }
    }
}
