//! What the database says of what the Player plays: the Media a Media File holds Parts of, and the
//! video, tracks and Keyframes its streams are made from.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::Context;
use sqlx_otel::QueryAnnotateExt;

use super::{stream_path::TrackId, tracks};
use crate::{
    db::{Pool, Transaction},
    domain::{
        accounts::preferences::Locale,
        contents::{ContentId, ExternalContentId, MediaId},
        library::{media_files::MediaFileId, tracks::HdrFormat},
    },
};

/// The Media the Player plays, with its Content, in one Locale.
pub(super) struct MediaRow {
    pub(super) media_id: MediaId,
    pub(super) media_title: Option<String>,
    pub(super) group_number: Option<i32>,
    pub(super) number_in_group: Option<i32>,
    pub(super) content_id: ContentId,
    pub(super) external_content_id: ExternalContentId,
    pub(super) content_title: String,
}

/// A Part of a Media that one of its Media Files holds. They come in the order the Player plays
/// them: by Part, and for each Part the copy that holds the most of them, then the oldest.
pub(super) struct HeldPartRow {
    pub(super) media_file_id: MediaFileId,
    pub(super) part_number: i32,
    pub(super) part_name: Option<String>,
}

/// The TV Show Episodes in the Library the Player moves to from the one it plays.
#[derive(Default)]
pub(super) struct EpisodesAround {
    /// The Episode before it, which Previous goes to
    pub(super) previous_media_id: Option<MediaId>,
    /// The next Episode its Media Files don't hold, which Next and the end of its last file go to
    pub(super) next_media_id: Option<MediaId>,
}

/// A Media File's video, as the Player streams it: where it is on disk, how long it plays, where it
/// can be cut, and the tracks it holds.
pub(super) struct MediaFileVideo {
    /// Where it is on disk: its Source's folder and its path
    pub(super) path: PathBuf,
    pub(super) duration: Duration,
    /// The whole file's, in bits per second
    pub(super) bit_rate: i64,
    /// When its Default Video Track can be cut, in seconds from its first frame, in order
    pub(super) keyframe_times: Vec<f64>,
    /// How many bytes of video each Keyframe holds, up to the next one, which says what the
    /// Original needs of a connection
    pub(super) keyframe_bytes: Vec<i64>,
    /// The Default Video Track, the one the Player plays
    pub(super) video_track: VideoTrack,
    pub(super) audio_tracks: Vec<AudioTrack>,
    pub(super) text_track_choices: Vec<TextTrack>,
    /// The language its Content was made in, as an ISO 639-1 code, which the Preferred Audio Track
    /// falls back to
    pub(super) original_language: Option<String>,
}

/// The Video Track the Player plays, with what says which Qualities it offers.
pub(super) struct VideoTrack {
    pub(super) id: TrackId,
    /// Its place among the file's streams, which ffmpeg maps
    pub(super) stream_index: i32,
    /// Such as `hevc`
    pub(super) codec: String,
    /// Such as `Main 10`
    pub(super) profile: Option<String>,
    pub(super) level: Option<i32>,
    pub(super) width: i32,
    pub(super) height: i32,
    pub(super) frame_rate: Option<f64>,
    /// In bits per second, when the file states it
    pub(super) bit_rate: Option<i64>,
    pub(super) bit_depth: Option<i32>,
    /// None for SDR
    pub(super) hdr_format: Option<HdrFormat>,
}

/// An Audio Track the Player offers, with what names it and says whether it's the Preferred Audio
/// Track.
#[derive(Clone, Debug)]
pub(super) struct AudioTrack {
    pub(super) id: TrackId,
    /// Its place among the file's streams, which ffmpeg maps
    pub(super) stream_index: i32,
    /// Its language as a canonical BCP 47 tag, such as `fr-CA`
    pub(super) language: Option<String>,
    /// As the file names it, such as `VFQ`
    pub(super) title: Option<String>,
    pub(super) is_default: bool,
    pub(super) is_commentary: bool,
    pub(super) is_audio_description: bool,
}

/// A Text Track the Player can offer, with what names it and says which choice it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TextTrack {
    pub(super) id: TrackId,
    /// The file its subtitles are in, which ffmpeg reads: the Media File's video, or one of its
    /// Subtitle Files
    pub(super) path: PathBuf,
    /// Its place among the streams of that file
    pub(super) stream_index: i32,
    /// Such as `subrip`, or `hdmv_pgs_subtitle` for pictures, which are never choices
    pub(super) codec: String,
    /// Its language as a canonical BCP 47 tag, such as `pt-BR`
    pub(super) language: Option<String>,
    /// Whether it only translates what the audio's language doesn't cover: a Forced Text Track
    pub(super) is_forced: bool,
    /// Whether it also describes sounds, for deaf and hard of hearing viewers: an SDH Text Track
    pub(super) is_sdh: bool,
}

/// Starts the transaction the reads of a Playback share, so that they all see the same database:
/// an import could otherwise add a Media File between them, and the Episodes around would disagree
/// with the files playing.
pub(super) async fn begin_snapshot(db: &Pool) -> anyhow::Result<Transaction> {
    let mut transaction = db.begin().await.context("failed to start a transaction")?;
    sqlx::query!("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .with_operation("SET", "transaction")
        .execute(&mut transaction)
        .await
        .context("failed to take a snapshot of what the Player plays")?;
    Ok(transaction)
}

/// Returns the Media in the Library with this ID, with its Content, in the Locale, or None when
/// there's no such Media or no Media File holds one of its Parts.
pub(super) async fn read_media(
    transaction: &mut Transaction,
    media_id: MediaId,
    locale: Locale,
) -> anyhow::Result<Option<MediaRow>> {
    let row = sqlx::query!(
        r#"
        SELECT m.id AS "media_id: MediaId", ml.title AS media_title, m.group_number,
            m.number_in_group, c.id AS "content_id: ContentId", c.content_type,
            c.main_external_id,
            coalesce(cl.title, c.original_title) AS "content_title!"
        FROM media_in_library i
        JOIN media m ON m.id = i.media_id
        JOIN contents c ON c.id = m.content_id
        -- A Media or a Content whose texts a refresh didn't save in the Locale still plays
        LEFT JOIN media_localizations ml ON ml.media_id = m.id AND ml.locale = $2
        LEFT JOIN content_localizations cl ON cl.content_id = c.id AND cl.locale = $2
        WHERE i.media_id = $1
        "#,
        media_id as MediaId,
        locale as Locale,
    )
    .with_operation("SELECT", "media_in_library")
    .fetch_optional(&mut *transaction)
    .await
    .context("failed to read the Media to play")?;

    let Some(row) = row else {
        return Ok(None);
    };
    let external_content_id =
        ExternalContentId::from_saved(row.content_type, &row.main_external_id)?;
    Ok(Some(MediaRow {
        media_id: row.media_id,
        media_title: row.media_title,
        group_number: row.group_number,
        number_in_group: row.number_in_group,
        content_id: row.content_id,
        external_content_id,
        content_title: row.content_title,
    }))
}

/// Returns the Parts of the Media that its Media Files hold, by Part in watching order, and for
/// each Part the Media File to play first: the copy holding the most of its Parts, then the oldest.
pub(super) async fn read_held_parts(
    transaction: &mut Transaction,
    media_id: MediaId,
) -> anyhow::Result<Vec<HeldPartRow>> {
    let rows = sqlx::query!(
        r#"
        SELECT fp.media_file_id AS "media_file_id: MediaFileId", p.number AS part_number,
            p.name AS part_name,
            count(*) OVER (PARTITION BY fp.media_file_id) AS "parts_held!"
        FROM media_parts p
        JOIN media_file_parts fp ON fp.media_part_id = p.id
        WHERE p.media_id = $1
        ORDER BY p.number, "parts_held!" DESC, fp.media_file_id
        "#,
        media_id as MediaId,
    )
    .with_operation("SELECT", "media_parts")
    .fetch_all(&mut *transaction)
    .await
    .context("failed to read the Media Files to play")?;

    Ok(rows
        .into_iter()
        .map(|row| HeldPartRow {
            media_file_id: row.media_file_id,
            part_number: row.part_number,
            part_name: row.part_name,
        })
        .collect())
}

/// Returns the TV Show Episodes in the Library the Player moves to from the Media: the one before
/// it, and the next one that the Media Files playing don't hold, such as Episode 3 after a file of
/// Episodes 1 and 2. Both are None for a Movie or a Sports Event.
pub(super) async fn read_episodes_around(
    transaction: &mut Transaction,
    media_id: MediaId,
    media_file_ids_playing: &[MediaFileId],
) -> anyhow::Result<EpisodesAround> {
    let episodes = sqlx::query_as!(
        EpisodesAround,
        r#"
        WITH playing AS (
            SELECT content_id FROM media WHERE id = $1 AND media_type = 'tv_show_episode'
        ),
        episodes AS (
            SELECT m.id,
                row_number() OVER (
                    -- Specials, which are season 0, play after the seasons
                    ORDER BY m.group_number IS NOT DISTINCT FROM 0,
                        m.group_number, m.number_in_group
                ) AS watching_order,
                EXISTS (
                    SELECT
                    FROM media_parts p
                    JOIN media_file_parts fp ON fp.media_part_id = p.id
                    WHERE p.media_id = m.id AND fp.media_file_id = ANY($2)
                ) AS is_in_the_files_playing
            FROM media m
            JOIN playing ON playing.content_id = m.content_id
            JOIN media_in_library i ON i.media_id = m.id
            WHERE m.media_type = 'tv_show_episode'
        ),
        -- Previous goes back one Episode, whatever the files playing hold
        previous_episode AS (
            SELECT id, lag(id) OVER (ORDER BY watching_order) AS media_id
            FROM episodes
        ),
        -- Next leaves out the Episodes the files playing hold: they're watched by then
        next_episode AS (
            SELECT id, lead(id) OVER (ORDER BY watching_order) AS media_id
            FROM episodes
            WHERE id = $1 OR NOT is_in_the_files_playing
        )
        SELECT previous_episode.media_id AS "previous_media_id: MediaId",
            next_episode.media_id AS "next_media_id: MediaId"
        FROM previous_episode
        JOIN next_episode ON next_episode.id = previous_episode.id
        WHERE previous_episode.id = $1
        "#,
        media_id as MediaId,
        media_file_ids_playing as &[MediaFileId],
    )
    .with_operation("SELECT", "media")
    .fetch_optional(&mut *transaction)
    .await
    .context("failed to read the TV Show Episodes around the Media")?;

    // No row for a Movie or a Sports Event, which no Episode follows
    Ok(episodes.unwrap_or_default())
}

/// Returns the Media File's video, with its tracks and Keyframes, or None when there's no such
/// Media File, when it's an ebook's or when it has no Video Track.
pub(super) async fn read_media_file_video(
    db: &Pool,
    media_file_id: MediaFileId,
) -> anyhow::Result<Option<MediaFileVideo>> {
    let file = sqlx::query!(
        r#"
        SELECT
            coalesce(s.local_root_folder_path, s.root_folder_path, s.path) AS "folder!",
            f.path, extract(epoch FROM f.duration)::double precision AS "duration!",
            f.bit_rate AS "bit_rate!", f.keyframe_times AS "keyframe_times!",
            f.keyframe_bytes AS "keyframe_bytes!", content.original_language
        FROM media_files f
        JOIN sources s ON s.id = f.source_id
        -- The Content of its first Part, as a file holds Parts of one Content
        LEFT JOIN LATERAL (
            SELECT c.original_language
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
    .fetch_optional(db)
    .await
    .context("failed to read the Media File to stream")?;

    let Some(file) = file else {
        return Ok(None);
    };
    let Some(video_track) = read_video_track(db, media_file_id).await? else {
        return Ok(None);
    };
    let audio_tracks = read_audio_tracks(db, media_file_id).await?;
    let folder = PathBuf::from(file.folder);
    let video_path = folder.join(file.path);
    let text_tracks = read_text_tracks(db, media_file_id, &folder, &video_path).await?;
    let text_track_choices =
        tracks::text_track_choices(text_tracks, file.original_language.as_deref());

    Ok(Some(MediaFileVideo {
        path: video_path,
        duration: Duration::try_from_secs_f64(file.duration).unwrap_or_default(),
        bit_rate: file.bit_rate,
        keyframe_times: file.keyframe_times,
        keyframe_bytes: file.keyframe_bytes,
        video_track,
        audio_tracks,
        text_track_choices,
        original_language: file.original_language,
    }))
}

/// Returns the Media File's Default Video Track: the one its file marks default, else its first.
async fn read_video_track(
    db: &Pool,
    media_file_id: MediaFileId,
) -> anyhow::Result<Option<VideoTrack>> {
    let row = sqlx::query!(
        r#"
        SELECT id, stream_index, codec, profile, level, width, height, frame_rate, bit_rate,
            bit_depth, hdr_format AS "hdr_format: HdrFormat"
        FROM video_tracks
        WHERE media_file_id = $1
        ORDER BY is_default DESC, stream_index
        LIMIT 1
        "#,
        media_file_id as MediaFileId,
    )
    .with_operation("SELECT", "video_tracks")
    .fetch_optional(db)
    .await
    .context("failed to read a Media File's Video Track")?;

    Ok(row.map(|row| VideoTrack {
        id: TrackId::new(row.id),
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
    }))
}

/// Returns the Media File's Audio Tracks, in the order its file holds them.
async fn read_audio_tracks(
    db: &Pool,
    media_file_id: MediaFileId,
) -> anyhow::Result<Vec<AudioTrack>> {
    let rows = sqlx::query!(
        r#"
        SELECT id, stream_index, language, title, is_default, is_commentary, is_audio_description
        FROM audio_tracks
        WHERE media_file_id = $1
        ORDER BY stream_index
        "#,
        media_file_id as MediaFileId,
    )
    .with_operation("SELECT", "audio_tracks")
    .fetch_all(db)
    .await
    .context("failed to read a Media File's Audio Tracks")?;

    Ok(rows
        .into_iter()
        .map(|row| AudioTrack {
            id: TrackId::new(row.id),
            stream_index: row.stream_index,
            language: row.language,
            title: row.title,
            is_default: row.is_default,
            is_commentary: row.is_commentary,
            is_audio_description: row.is_audio_description,
        })
        .collect())
}

/// Returns the Media File's Text Tracks, those in its video first, then those of its Subtitle
/// Files, each with the file ffmpeg reads it from: the video, or a Subtitle File under the
/// Source's folder.
async fn read_text_tracks(
    db: &Pool,
    media_file_id: MediaFileId,
    folder: &Path,
    video: &Path,
) -> anyhow::Result<Vec<TextTrack>> {
    let rows = sqlx::query!(
        r#"
        SELECT t.id, t.stream_index, t.codec, t.language, t.is_forced, t.is_sdh,
            s.path AS "subtitle_file_path?"
        FROM text_tracks t
        LEFT JOIN subtitle_files s ON s.id = t.subtitle_file_id
        WHERE t.media_file_id = $1
        ORDER BY s.path NULLS FIRST, t.stream_index
        "#,
        media_file_id as MediaFileId,
    )
    .with_operation("SELECT", "text_tracks")
    .fetch_all(db)
    .await
    .context("failed to read a Media File's Text Tracks")?;

    Ok(rows
        .into_iter()
        .map(|row| TextTrack {
            id: TrackId::new(row.id),
            path: row
                .subtitle_file_path
                .map_or_else(|| video.to_path_buf(), |path| folder.join(path)),
            stream_index: row.stream_index,
            codec: row.codec,
            language: row.language,
            is_forced: row.is_forced,
            is_sdh: row.is_sdh,
        })
        .collect())
}
