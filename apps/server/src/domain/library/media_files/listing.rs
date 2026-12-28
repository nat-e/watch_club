//! The Media Browser's list: every Media File, Unmatched ones included, 20 at a time, with what
//! each one holds and its tracks.
//!
//! A page takes a few queries, whatever its size: one counts the files that match, one reads the
//! page, and one per kind reads its files' Parts and tracks, all in one snapshot.

use std::{collections::HashMap, num::NonZeroU32};

use anyhow::Context;
use jiff::{Timestamp, civil::Date};
use serde::{Deserialize, Serialize};
use sqlx::types::Json;
use sqlx_otel::QueryAnnotateExt;
use utoipa::ToSchema;

use super::MediaFileId;
use crate::{
    db::{self, Pool, Transaction},
    domain::{
        accounts::preferences::Locale,
        contents::{ContentId, ExternalContentId, Image, MediaId, MediaType},
        library::tracks::{self, AudioTrack, Definition, TextTrack, TrackId, VideoTrack},
        sources::SourceId,
    },
};

/// The most Media Files a page holds
const PAGE_SIZE: u32 = 20;

/// What the Media Browser lists: the Media Files that match every filter, in the sort's order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaFileQuery {
    /// Keeps the files that have every word in their path or their Content's title in the Locale,
    /// in any order, whatever the case and accents. Blank keeps them all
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
    /// Its Default Video Track's, or null for an ebook
    #[schema(required = true)]
    pub definition: Option<Definition>,
    /// When an import first brought it in
    #[schema(value_type = String, format = DateTime)]
    pub added_at: Timestamp,
    /// The Content of the Media it holds Parts of, in the Locale, or null when it's Unmatched
    #[schema(required = true)]
    pub content: Option<MediaFileContent>,
    /// In watching order, such as two TV Show Episodes
    pub parts: Vec<HeldPart>,
    pub video_tracks: Vec<VideoTrack>,
    pub audio_tracks: Vec<MediaFileAudioTrack>,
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

/// An Audio Track of a Media File, with its Track Correction if it has one, and what was detected in
/// its file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct MediaFileAudioTrack {
    pub id: TrackId,
    #[serde(flatten)]
    pub track: AudioTrack,
    pub detected: DetectedAudioTrack,
}

/// The details detected in an Audio Track's file, which a Track Correction overrides.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct DetectedAudioTrack {
    #[schema(required = true)]
    pub language: Option<String>,
}

/// A Text Track of a Media File, with its Track Correction if it has one, what was detected in its
/// file, and the Subtitle File it's in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct MediaFileTextTrack {
    pub id: TrackId,
    #[serde(flatten)]
    pub track: TextTrack,
    pub detected: DetectedTextTrack,
    /// The path of its Subtitle File, relative to its Source's folder, or null when it's in the
    /// video
    #[schema(required = true)]
    pub subtitle_file_path: Option<String>,
}

/// The details detected in a Text Track's file, which a Track Correction overrides.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct DetectedTextTrack {
    #[schema(required = true)]
    pub language: Option<String>,
    pub is_forced: bool,
    pub is_sdh: bool,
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

    // One snapshot for the counts, the page and its Parts and tracks, which a match by hand or an
    // import could otherwise change in between
    let mut transaction = db::begin_snapshot(db).await?;
    // Plans for the filters and sort at hand: a plan for any of them, which Postgres keeps for a
    // statement it prepared often, can't use the indexes that some of them can
    sqlx::query!("SET LOCAL plan_cache_mode = force_custom_plan")
        .with_operation("SET", "plan_cache_mode")
        .execute(&mut transaction)
        .await
        .context("failed to plan the Media Files' queries")?;

    // Both counts at once, as the Unmatched filter is the only one they don't share. The words, paths
    // and titles compare in lowercase and without accents. Their collation knows the letters of every
    // alphabet, unlike the database's own when its locale is C.
    //
    // MATERIALIZED prepares the words once, not again for each file, and the check of `cardinality`
    // spares a blank search the lookup of the words and titles
    let counts = sqlx::query!(
        r#"
        WITH query_word AS MATERIALIZED (
            SELECT lower(unaccent(word) COLLATE "und-x-icu") AS word
            FROM unnest($2::text[]) AS word
        )
        SELECT count(*) AS "total!",
            count(*) FILTER (
                WHERE NOT EXISTS (SELECT FROM media_file_parts p WHERE p.media_file_id = f.id)
            ) AS "unmatched!"
        FROM media_files f
        WHERE ($1::uuid IS NULL OR f.source_id = $1)
            AND (cardinality($2::text[]) = 0 OR NOT EXISTS (
                SELECT FROM query_word q
                WHERE strpos(lower(unaccent(f.path) COLLATE "und-x-icu"), q.word) = 0
                    AND NOT EXISTS (
                        SELECT FROM media_file_parts fp
                        JOIN media_parts p ON p.id = fp.media_part_id
                        JOIN media m ON m.id = p.media_id
                        JOIN content_localizations l
                            ON l.content_id = m.content_id AND l.locale = $3
                        WHERE fp.media_file_id = f.id
                            AND strpos(lower(unaccent(l.title) COLLATE "und-x-icu"), q.word) > 0
                    )
            ))
        "#,
        query.source_id as Option<SourceId>,
        &words as &[&str],
        locale as Locale,
    )
    .with_operation("SELECT", "media_files")
    .fetch_one(&mut transaction)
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
    let media_files = if total_count == 0 {
        Vec::new()
    } else {
        read_page(&mut transaction, query, &words, page, locale).await?
    };
    transaction
        .commit()
        .await
        .context("failed to end the snapshot of the Media Files")?;

    Ok(MediaFilePage {
        media_files,
        page,
        page_size: PAGE_SIZE,
        total_count,
        unmatched_count: counts.unmatched,
    })
}

/// Returns the page of the Media Files that match the query, whose search is split into `words`,
/// with their Parts and tracks.
async fn read_page(
    transaction: &mut Transaction,
    query: &MediaFileQuery,
    words: &[&str],
    page: u32,
    locale: Locale,
) -> anyhow::Result<Vec<MediaFile>> {
    let offset = i64::from(page - 1) * i64::from(PAGE_SIZE);

    // A file's Content is that of any Part it holds, as they're all of one Content. Its sort key is
    // that Content's title, or its file's name when it's Unmatched, in Unicode's root collation, as
    // in Browse
    let rows = sqlx::query!(
        r#"
        WITH query_word AS MATERIALIZED (
            SELECT lower(unaccent(word) COLLATE "und-x-icu") AS word
            FROM unnest($2::text[]) AS word
        ),
        listed AS (
            SELECT f.id, f.source_id, f.path, f.size, f.format, f.duration, f.bit_rate,
                held.content_id, l.title, l.poster,
                coalesce(l.title, substring(f.path FROM '[^/]*$')) COLLATE "und-x-icu"
                    AS title_key
            FROM media_files f
            LEFT JOIN LATERAL (
                SELECT m.content_id
                FROM media_file_parts fp
                JOIN media_parts p ON p.id = fp.media_part_id
                JOIN media m ON m.id = p.media_id
                WHERE fp.media_file_id = f.id
                LIMIT 1
            ) held ON true
            LEFT JOIN content_localizations l
                ON l.content_id = held.content_id AND l.locale = $4
            WHERE ($1::uuid IS NULL OR f.source_id = $1)
                -- The same match as the count's, on the title joined above
                AND (cardinality($2::text[]) = 0 OR NOT EXISTS (
                    SELECT FROM query_word q
                    WHERE strpos(lower(unaccent(f.path) COLLATE "und-x-icu"), q.word) = 0
                        -- An Unmatched file has no title to find the word in
                        AND coalesce(
                            strpos(lower(unaccent(l.title) COLLATE "und-x-icu"), q.word), 0
                        ) = 0
                ))
                AND (NOT $3 OR held.content_id IS NULL)
        )
        SELECT f.id AS "id!: MediaFileId", f.source_id AS "source_id!: SourceId",
            s.media_type AS "media_type!", f.path AS "path!", f.size AS "size!",
            f.format AS "format!", extract(epoch FROM f.duration)::float8 AS duration_seconds,
            f.bit_rate, uuid_extract_timestamp(f.id) AS "added_at!",
            c.id AS "content_id?", c.content_type AS "content_type?",
            c.main_external_id AS "main_external_id?", f.title AS "title?",
            f.poster AS "poster?: Json<Image>", c.release_date AS "release_date?"
        FROM listed f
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
    .fetch_all(&mut *transaction)
    .await
    .context("failed to read a page of the Media Files")?;

    let file_ids: Vec<MediaFileId> = rows.iter().map(|row| row.id).collect();
    let mut parts = read_parts(transaction, &file_ids, locale).await?;
    let mut tracks_by_file = read_tracks(transaction, &file_ids).await?;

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
            let file_tracks = tracks_by_file.remove(&row.id).unwrap_or_default();
            Ok(MediaFile {
                id: row.id,
                source_id: row.source_id,
                media_type: row.media_type,
                path: row.path,
                size: row.size,
                format: row.format,
                duration_seconds: row.duration_seconds,
                bit_rate: row.bit_rate,
                definition: tracks::default_video_track(&file_tracks.video)
                    .map(|track| Definition::of_size(track.width, track.height)),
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
    transaction: &mut Transaction,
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
        JOIN media_in_watching_order o ON o.media_id = m.id
        LEFT JOIN media_localizations l ON l.media_id = m.id AND l.locale = $2
        WHERE fp.media_file_id = ANY($1)
        ORDER BY o.watching_order, p.number
        "#,
        file_ids as &[MediaFileId],
        locale as Locale,
    )
    .with_operation("SELECT", "media_file_parts")
    .fetch_all(&mut *transaction)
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
    audio: Vec<MediaFileAudioTrack>,
    text: Vec<MediaFileTextTrack>,
}

/// Returns the Video, Audio and Text Tracks of each of the Media Files, in their order in their
/// files, with the video's Text Tracks before its Subtitle Files'.
async fn read_tracks(
    transaction: &mut Transaction,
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
    .fetch_all(&mut *transaction)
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
        SELECT media_file_id AS "media_file_id: MediaFileId", id, stream_index, codec,
            coalesce(corrected_language, language) AS language, language AS detected_language,
            title, channels, is_default, is_commentary, is_audio_description
        FROM audio_tracks
        WHERE media_file_id = ANY($1)
        ORDER BY stream_index
        "#,
        file_ids as &[MediaFileId],
    )
    .with_operation("SELECT", "audio_tracks")
    .fetch_all(&mut *transaction)
    .await
    .context("failed to read the Audio Tracks")?;
    for row in audio_tracks {
        tracks
            .entry(row.media_file_id)
            .or_default()
            .audio
            .push(MediaFileAudioTrack {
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
                detected: DetectedAudioTrack {
                    language: row.detected_language,
                },
            });
    }

    let text_tracks = sqlx::query!(
        r#"
        SELECT t.media_file_id AS "media_file_id: MediaFileId", t.id, t.stream_index, t.codec,
            t.title, t.is_default, coalesce(t.corrected_language, t.language) AS language,
            coalesce(t.corrected_is_forced, t.is_forced) AS "is_forced!",
            coalesce(t.corrected_is_sdh, t.is_sdh) AS "is_sdh!",
            t.language AS detected_language, t.is_forced AS detected_is_forced,
            t.is_sdh AS detected_is_sdh, s.path AS "subtitle_file_path?"
        FROM text_tracks t
        LEFT JOIN subtitle_files s ON s.id = t.subtitle_file_id
        WHERE t.media_file_id = ANY($1)
        ORDER BY s.path NULLS FIRST, t.stream_index
        "#,
        file_ids as &[MediaFileId],
    )
    .with_operation("SELECT", "text_tracks")
    .fetch_all(&mut *transaction)
    .await
    .context("failed to read the Text Tracks")?;
    for row in text_tracks {
        tracks
            .entry(row.media_file_id)
            .or_default()
            .text
            .push(MediaFileTextTrack {
                id: row.id,
                track: TextTrack {
                    stream_index: row.stream_index,
                    codec: row.codec,
                    language: row.language,
                    title: row.title,
                    is_default: row.is_default,
                    is_forced: row.is_forced,
                    is_sdh: row.is_sdh,
                },
                detected: DetectedTextTrack {
                    language: row.detected_language,
                    is_forced: row.detected_is_forced,
                    is_sdh: row.detected_is_sdh,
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
