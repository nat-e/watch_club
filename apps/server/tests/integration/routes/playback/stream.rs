use std::{io::Write, path::Path, process::Command};

use axum::http::StatusCode;
use sqlx::PgPool;
use watch_club::domain::{
    contents::{ContentType, MediaType},
    library::media_files::MediaFileId,
    sources::SourceId,
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client, videos};

/// Temporary debugging: how many videos the tests saved, so each gets an ID of its own.
static VIDEOS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Saves a Media File of the video, this many seconds long, with one Audio Track and a Keyframe
/// every 10 seconds, and returns the ID and the Media it holds the only Part of.
async fn save_video(
    db: &watch_club::db::Pool,
    video: &Path,
    seconds: u32,
) -> (MediaFileId, String) {
    let folder = video.parent().unwrap().to_string_lossy().into_owned();
    let name = video.file_name().unwrap().to_string_lossy().into_owned();
    let keyframe_times: Vec<f64> = (0..seconds / 10)
        .map(|number| f64::from(number * 10))
        .collect();
    let keyframe_bytes: Vec<i64> = vec![1000; keyframe_times.len()];

    let source_id = sqlx::query_scalar!(
        r#"
        INSERT INTO sources (source_type, media_type, path)
        VALUES ('filesystem', $1, $2)
        RETURNING id AS "id: SourceId"
        "#,
        MediaType::Movie as MediaType,
        folder,
    )
    .fetch_one(db)
    .await
    .unwrap();

    let media_file_id = sqlx::query_scalar!(
        r#"
        INSERT INTO media_files (
            source_id, path, size, modified_at, changed_at, format, duration, bit_rate,
            keyframe_times, keyframe_bytes
        )
        VALUES ($1, $2, 400000, now(), now(), 'matroska,webm', make_interval(secs => $3), 100000,
            $4, $5)
        RETURNING id AS "id: MediaFileId"
        "#,
        source_id as SourceId,
        name,
        f64::from(seconds),
        &keyframe_times,
        &keyframe_bytes,
    )
    .fetch_one(db)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        WITH video AS (
            INSERT INTO video_tracks (
                media_file_id, stream_index, codec, profile, level, width, height, frame_rate,
                bit_rate, bit_depth, hdr_format, is_default
            )
            VALUES ($1, 0, 'h264', 'High', 30, 64, 48, 10, 100000, 8, NULL, true)
        )
        INSERT INTO audio_tracks (
            media_file_id, stream_index, codec, language, title, channels, is_default,
            is_commentary, is_audio_description
        )
        VALUES ($1, 1, 'aac', 'fr', 'Français VFQ', 2, true, false, false)
        "#,
        media_file_id as MediaFileId,
    )
    .execute(db)
    .await
    .unwrap();

    let external_id = format!(
        "194{}",
        VIDEOS.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
    );
    let movie_id = support::create_content(
        db,
        ContentType::Movie,
        &external_id,
        "Amélie",
        Some("2001-04-25"),
    )
    .await;
    let media_id = support::media_ids(db, movie_id).await[0];
    support::hold_part(db, media_file_id, media_id, 1).await;
    (media_file_id, media_id.to_string())
}

/// Says that the Media File's video is as tall and as heavy as a 1080p release of 5 Mbit/s, which
/// a clip of 64 × 48 pixels stands in for: its stream then offers the lower Qualities below its
/// Original, each one scaled from what the Original takes.
async fn save_a_1080p_video_track(db: &watch_club::db::Pool, media_file_id: MediaFileId) {
    sqlx::query!(
        "UPDATE video_tracks SET width = 1920, height = 1080 WHERE media_file_id = $1",
        media_file_id as MediaFileId,
    )
    .execute(db)
    .await
    .unwrap();

    // Its Keyframes are 10 seconds apart, so each one holds 10 seconds of a 5 Mbit/s video
    sqlx::query!(
        r#"
        UPDATE media_files
        SET keyframe_bytes = array_fill(5000000 * 10 / 8, ARRAY[cardinality(keyframe_times)])
        WHERE id = $1
        "#,
        media_file_id as MediaFileId,
    )
    .execute(db)
    .await
    .unwrap();
}

/// Saves a Text Track of the Media File's video, in this language, and returns its ID.
async fn save_text_track(
    db: &watch_club::db::Pool,
    media_file_id: MediaFileId,
    stream_index: i32,
    codec: &str,
    language: &str,
) -> String {
    sqlx::query_scalar!(
        r#"
        INSERT INTO text_tracks (
            media_file_id, stream_index, codec, language, is_default, is_forced, is_sdh
        )
        VALUES ($1, $2, $3, $4, false, false, false)
        RETURNING id
        "#,
        media_file_id as MediaFileId,
        stream_index,
        codec,
        language,
    )
    .fetch_one(db)
    .await
    .unwrap()
    .to_string()
}

/// Writes a Subtitle File beside the video, under a name of its own, and returns that name.
fn write_subtitle_file(video: &Path, name: &str, subtitles: &[u8]) -> String {
    let file_name = format!(
        "{}.{name}.srt",
        video.file_stem().unwrap().to_string_lossy()
    );
    std::fs::write(video.with_file_name(&file_name), subtitles).unwrap();
    file_name
}

/// Saves a Subtitle File of the Media File with its one Text Track, and returns the track's ID.
async fn save_subtitle_file_track(
    db: &watch_club::db::Pool,
    media_file_id: MediaFileId,
    path: &str,
) -> String {
    let subtitle_file_id = sqlx::query_scalar!(
        r#"
        INSERT INTO subtitle_files (media_file_id, path, size, modified_at, changed_at)
        VALUES ($1, $2, 100, now(), now())
        RETURNING id
        "#,
        media_file_id as MediaFileId,
        path,
    )
    .fetch_one(db)
    .await
    .unwrap();

    sqlx::query_scalar!(
        r#"
        INSERT INTO text_tracks (
            media_file_id, subtitle_file_id, stream_index, codec, language, is_default, is_forced,
            is_sdh
        )
        VALUES ($1, $2, 0, 'subrip', 'en', false, false, false)
        RETURNING id
        "#,
        media_file_id as MediaFileId,
        subtitle_file_id,
    )
    .fetch_one(db)
    .await
    .unwrap()
    .to_string()
}

/// Returns what ffprobe reads from the header and the segment together, as a player does: one
/// line of comma-separated values per packet of the stream and entries the arguments name.
fn probe_packets(header: &[u8], segment: &[u8], probe_args: &[&str]) -> Vec<String> {
    // A temporary file, which goes away when it drops, even if the test panics
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("segments");
    std::fs::create_dir_all(&folder).unwrap();
    let mut file = tempfile::Builder::new()
        .suffix(".mp4")
        .tempfile_in(&folder)
        .unwrap();
    file.write_all(header).unwrap();
    file.write_all(segment).unwrap();
    file.flush().unwrap();

    let output = Command::new("ffprobe")
        .args(["-hide_banner", "-loglevel", "error"])
        .args(probe_args)
        .args(["-of", "csv=p=0"])
        .arg(file.path())
        .output()
        .expect("ffprobe runs, as mise installs it");
    assert!(output.status.success(), "ffprobe failed");

    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| line.trim_end_matches(',').to_owned())
        .collect()
}

/// Returns when the segment's first frame shows, in seconds of the stream's timeline.
fn starts_at(header: &[u8], segment: &[u8]) -> f64 {
    let times = probe_packets(
        header,
        segment,
        &["-select_streams", "v:0", "-show_entries", "packet=pts_time"],
    );

    let first = times.first().expect("the segment holds frames");
    first.parse().unwrap()
}

/// How long one AAC frame lasts, in seconds: the 1024 samples at 48 kHz every run's audio starts
/// on
const AAC_FRAME_SECONDS: f64 = 1024.0 / 48_000.0;

/// How far the segments' times sit from the video's own, which every run adds so that the first
/// frames of a video aren't shown at a negative time
const STREAM_TIME_OFFSET: f64 = 10.0;

/// Temporary debugging: says what the file holds, to tell a bad header from a bad segment.
fn describe(name: &str, bytes: &[u8]) -> String {
    let mut boxes = Vec::new();
    let mut at = 0;
    while at + 8 <= bytes.len() {
        let size = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        let kind = String::from_utf8_lossy(&bytes[at + 4..at + 8]).into_owned();
        boxes.push(format!("{kind}:{size}"));
        if size < 8 {
            boxes.push("<bad size>".to_owned());
            break;
        }
        at += size;
    }
    let overrun = if at > bytes.len() {
        format!(", last box runs {} bytes past the end", at - bytes.len())
    } else {
        String::new()
    };
    format!(
        "{name}: {} bytes, boxes [{}]{overrun}",
        bytes.len(),
        boxes.join(" "),
    )
}

/// Temporary debugging: every file of the test's cache folders, with its size.
fn cache_files() -> String {
    fn walk(folder: &Path, found: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, found);
            } else {
                let size = path
                    .metadata()
                    .map_or(-1, |file| i64::try_from(file.len()).unwrap_or(-2));
                found.push(format!("{} {size}", path.display()));
            }
        }
    }

    let prefix = format!("watch_club-test-{}-", std::process::id());
    let mut found = Vec::new();
    if let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with(&prefix) {
                walk(&entry.path(), &mut found);
            }
        }
    }
    found.join("; ")
}

/// Temporary debugging: what ffprobe says of the header and the segment together.
fn probe_report(header: &[u8], segment: &[u8]) -> String {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("segments");
    std::fs::create_dir_all(&folder).unwrap();
    let mut file = tempfile::Builder::new()
        .suffix(".mp4")
        .tempfile_in(&folder)
        .unwrap();
    file.write_all(header).unwrap();
    file.write_all(segment).unwrap();
    file.flush().unwrap();

    let output = Command::new("ffprobe")
        .args(["-hide_banner", "-loglevel", "warning"])
        .args(["-show_streams", "-show_entries", "stream=index,codec_name"])
        .args(["-of", "csv=p=0"])
        .arg(file.path())
        .output()
        .unwrap();
    format!(
        "streams [{}] exit {:?} errors [{}]",
        String::from_utf8_lossy(&output.stdout)
            .replace('\n', " | ")
            .trim(),
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
            .replace('\n', " | ")
            .trim(),
    )
}

/// Temporary debugging: how many audio packets the header and segment hold.
fn audio_packets(header: &[u8], segment: &[u8]) -> usize {
    probe_packets(
        header,
        segment,
        &[
            "-select_streams",
            "a:0",
            "-show_entries",
            "packet=pts_time,duration_time",
        ],
    )
    .iter()
    .filter(|line| line.contains(','))
    .count()
}

/// Returns when a segment's audio starts and ends, in seconds of the stream's timeline: the
/// first packet's time, and where the last one's samples run out.
fn audio_span(header: &[u8], segment: &[u8]) -> (f64, f64) {
    let packets = probe_packets(
        header,
        segment,
        &[
            "-select_streams",
            "a:0",
            "-show_entries",
            "packet=pts_time,duration_time",
        ],
    );

    let times: Vec<(f64, f64)> = packets
        .iter()
        .filter_map(|line| line.split_once(','))
        .map(|(start, duration)| (start.parse().unwrap(), duration.parse().unwrap()))
        .collect();

    let (first, _) = *times.first().expect("the segment holds audio");
    let (last, duration) = *times.last().expect("the segment holds audio");
    (first, last + duration)
}

/// Returns the stream URL of the Media's only Media File, which carries the User's stream token.
async fn stream_url(browser: &mut Client, media_id: &str) -> String {
    let playback = browser
        .get(&format!("/api/media/{media_id}/playback"))
        .await;
    assert_eq!(playback.status, StatusCode::OK, "{playback:?}");
    playback.body["media_files"][0]["stream_url"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[database_test]
async fn streams_a_media_file_from_its_master_playlist_to_its_segments(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let (_, media_id) = save_video(&db, videos::long_mkv(), 30).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, &media_id).await;
    let (stream, token) = stream_url.rsplit_once("/main.m3u8?token=").unwrap();

    let response = browser.get(&stream_url).await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    let master = response.body.as_str().unwrap().to_owned();
    // The video is H.264, so it plays as it is, with its one Audio Track as the default
    assert!(master.contains("original.m3u8"), "{master}");
    assert!(!master.contains("720p.m3u8"), "{master}");
    assert!(master.contains("DEFAULT=YES"), "{master}");

    let playlist_path = master
        .lines()
        .find(|line| line.starts_with("video/"))
        .unwrap();
    let response = browser.get(&format!("{stream}/{playlist_path}")).await;
    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    let playlist = response.body.as_str().unwrap().to_owned();
    assert!(playlist.contains("#EXT-X-ENDLIST"), "{playlist}");

    // A media playlist writes its segments beside itself, such as `original/0.m4s`
    let playlist_folder = playlist_path
        .split('?')
        .next()
        .unwrap()
        .rsplit_once('/')
        .unwrap()
        .0;
    let segment_path = playlist
        .lines()
        .find(|line| line.ends_with(&format!("0.m4s?token={token}")))
        .unwrap();
    let segment = browser
        .get(&format!("{stream}/{playlist_folder}/{segment_path}"))
        .await;

    assert_eq!(segment.status, StatusCode::OK, "{segment:?}");
    assert_eq!(
        segment.headers.get("content-type").unwrap(),
        "video/iso.segment",
    );
}

#[database_test]
async fn streams_the_lower_qualities_of_a_tall_original(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let (media_file_id, media_id) = save_video(&db, videos::long_mkv(), 30).await;
    save_a_1080p_video_track(&db, media_file_id).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, &media_id).await;
    let (stream, token) = stream_url.rsplit_once("/main.m3u8?token=").unwrap();
    let master = browser
        .get(&stream_url)
        .await
        .body
        .as_str()
        .unwrap()
        .to_owned();

    // A 1080p H.264 Original plays as it is, with the lower Qualities for slower connections
    assert!(master.contains("original.m3u8"), "{master}");
    assert!(master.contains("720p.m3u8"), "{master}");
    // Its 480p video takes the share of a 5 Mbit/s Original that its pixels are, peaks a fifth
    // above that, and plays with 160 kbit/s of audio
    assert!(
        master.contains("BANDWIDTH=1345184,AVERAGE-BANDWIDTH=1147654,RESOLUTION=854x480"),
        "{master}",
    );

    let quality = master
        .lines()
        .find(|line| line.contains("/480p.m3u8"))
        .unwrap()
        .split('?')
        .next()
        .unwrap()
        .trim_end_matches(".m3u8");
    let encoded = browser
        .get(&format!("{stream}/{quality}/2.m4s?token={token}"))
        .await;
    let header = browser
        .get(&format!("{stream}/{quality}/init.mp4?token={token}"))
        .await;

    assert_eq!(encoded.status, StatusCode::OK, "{encoded:?}");
    // Its third segment starts 20 seconds in, where the Original's does: a player switches
    // Quality at any segment, so every Quality is cut the same way
    let starts = starts_at(&header.bytes, &encoded.bytes) - STREAM_TIME_OFFSET;
    assert!(
        (starts - 20.0).abs() < 0.05,
        "the segment starts at {starts}"
    );
}

#[database_test]
async fn cuts_a_file_whose_times_start_late_where_its_playlist_says(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    // Its times start at 1000 seconds, where its Keyframes count from its first frame
    let (_, media_id) = save_video(&db, videos::starts_late_mkv(), 30).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, &media_id).await;
    let (stream, token) = stream_url.rsplit_once("/main.m3u8?token=").unwrap();
    let master = browser
        .get(&stream_url)
        .await
        .body
        .as_str()
        .unwrap()
        .to_owned();
    let quality = master
        .lines()
        .find(|line| line.starts_with("video/"))
        .unwrap()
        .split('?')
        .next()
        .unwrap()
        .trim_end_matches(".m3u8");

    // The third segment, which a run that seeks into the file makes, then the first, which a run
    // from the start makes
    let third = browser
        .get(&format!("{stream}/{quality}/2.m4s?token={token}"))
        .await;
    let first = browser
        .get(&format!("{stream}/{quality}/0.m4s?token={token}"))
        .await;
    let header = browser
        .get(&format!("{stream}/{quality}/init.mp4?token={token}"))
        .await;

    assert_eq!(third.status, StatusCode::OK, "{third:?}");
    assert_eq!(first.status, StatusCode::OK, "{first:?}");
    // Its playlist lists two segments of 10 seconds before the third
    let between = starts_at(&header.bytes, &third.bytes) - starts_at(&header.bytes, &first.bytes);
    assert!((between - 20.0).abs() < 0.2, "{between} seconds apart");
}

/// Temporary debugging: prints the server's spans and events into the test's output.
fn trace_runs() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::INFO)
            .with_span_events(tracing_subscriber::fmt::format::FmtSpan::CLOSE)
            .with_test_writer()
            .finish();
        let _ = tracing::subscriber::set_global_default(subscriber);
    });
}

#[database_test]
async fn joins_the_audio_segments_of_two_runs(db: PgPool) {
    trace_runs();
    // Temporary debugging: plays the same stream several times, to catch a failure that is rare
    for attempt in 0..8 {
        println!("--- attempt {attempt} ---");
        joins_the_audio_segments_of_two_runs_once(db.clone(), attempt).await;
    }
}

async fn joins_the_audio_segments_of_two_runs_once(db: PgPool, attempt: u32) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, &format!("ada{attempt}")).await;
    // 130 seconds in segments of 10 seconds: a run makes about 2 minutes, so the first twelve
    // segments are one run's and the thirteenth is another's
    let (_, media_id) = save_video(&db, videos::two_runs_ac3_mkv(), 130).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, &media_id).await;
    let (stream, token) = stream_url.rsplit_once("/main.m3u8?token=").unwrap();
    let master = browser
        .get(&stream_url)
        .await
        .body
        .as_str()
        .unwrap()
        .to_owned();
    let track = master
        .split("URI=\"audio/")
        .nth(1)
        .unwrap()
        .split(".m3u8")
        .next()
        .unwrap()
        .to_owned();

    // The first segment comes from a run that reads the file from its start, and the thirteenth
    // from one that seeks to 110 seconds, which the first run never reaches
    let first = browser
        .get(&format!("{stream}/audio/{track}/0.m4s?token={token}"))
        .await;
    let after_a_seek = browser
        .get(&format!("{stream}/audio/{track}/12.m4s?token={token}"))
        .await;
    let before_it = browser
        .get(&format!("{stream}/audio/{track}/11.m4s?token={token}"))
        .await;
    let header = browser
        .get(&format!("{stream}/audio/{track}/init.mp4?token={token}"))
        .await;

    assert_eq!(first.status, StatusCode::OK, "{first:?}");
    assert_eq!(after_a_seek.status, StatusCode::OK, "{after_a_seek:?}");
    assert_eq!(before_it.status, StatusCode::OK, "{before_it:?}");

    // Temporary debugging: says which file is empty, and what each one holds
    let segments = [
        ("segment 0", &first.bytes),
        ("segment 12", &after_a_seek.bytes),
        ("segment 11", &before_it.bytes),
    ];
    let counts: Vec<(&str, usize)> = segments
        .iter()
        .map(|(name, bytes)| (*name, audio_packets(&header.bytes, bytes)))
        .collect();
    if counts.iter().any(|(_, packets)| *packets == 0) {
        // Reads the empty segment again: the cache folder may hold more of it by now
        let again = browser
            .get(&format!("{stream}/audio/{track}/11.m4s?token={token}"))
            .await;
        panic!(
            "packets {counts:?}; header status {:?}; {}; {}; probe of the header with segment 0: \
             {}; segment 11 again: {} bytes; cache holds {}",
            header.status,
            describe("header", &header.bytes),
            segments
                .iter()
                .map(|(name, bytes)| describe(name, bytes))
                .collect::<Vec<_>>()
                .join("; "),
            probe_report(&header.bytes, &first.bytes),
            again.bytes.len(),
            cache_files(),
        );
    }

    // Both runs put their AAC frames on one grid: a whole number of frames apart
    let (from_the_start, _) = audio_span(&header.bytes, &first.bytes);
    let (starts, _) = audio_span(&header.bytes, &after_a_seek.bytes);
    let frames = (starts - from_the_start) / AAC_FRAME_SECONDS;
    assert!(
        (frames - frames.round()).abs() < 0.05,
        "the two runs' frames sit {} frames apart",
        frames - frames.round(),
    );

    // So the segment of one run starts on the sample where the segment before it, of another
    // run, runs out, give or take the rounding of the times ffprobe reads
    let (_, ends) = audio_span(&header.bytes, &before_it.bytes);
    assert!(
        (starts - ends).abs() < 0.0001,
        "the segments of two runs leave {} ms between them",
        (starts - ends) * 1000.0,
    );
}

#[database_test]
async fn streams_a_text_track_as_webvtt_segments(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let (media_file_id, media_id) = save_video(&db, videos::with_subtitles(), 30).await;
    // Its first subtitle stream, which holds one line at the start of the video
    let track = save_text_track(&db, media_file_id, 2, "subrip", "en").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, &media_id).await;
    let (stream, token) = stream_url.rsplit_once("/main.m3u8?token=").unwrap();

    let master = browser
        .get(&stream_url)
        .await
        .body
        .as_str()
        .unwrap()
        .to_owned();

    assert!(
        master.contains(
            "#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"subtitles\",NAME=\"English\",LANGUAGE=\"en\"",
        ),
        "{master}",
    );
    assert!(master.contains("SUBTITLES=\"subtitles\""), "{master}");

    let playlist = browser
        .get(&format!("{stream}/subtitles/{track}.m3u8?token={token}"))
        .await;
    assert_eq!(playlist.status, StatusCode::OK, "{playlist:?}");
    let playlist = playlist.body.as_str().unwrap().to_owned();
    // A 30-second video gives one 2-minute segment, and WebVTT needs no header
    assert!(playlist.contains("#EXTINF:30.000,"), "{playlist}");
    assert!(!playlist.contains("#EXT-X-MAP"), "{playlist}");

    let segment = browser
        .get(&format!("{stream}/subtitles/{track}/0.vtt?token={token}"))
        .await;

    assert_eq!(segment.status, StatusCode::OK, "{segment:?}");
    assert_eq!(segment.headers.get("content-type").unwrap(), "text/vtt");
    let webvtt = segment.body.as_str().unwrap();
    assert!(
        webvtt.starts_with("WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:900000,LOCAL:00:00:00.000\n"),
        "{webvtt}",
    );
    assert!(webvtt.contains("Line 1"), "{webvtt}");
}

#[database_test]
async fn streams_a_text_track_of_a_subtitle_file(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let video = videos::with_subtitles();
    let (media_file_id, media_id) = save_video(&db, video, 30).await;
    let subtitles = "1\n00:00:00,000 --> 00:00:02,000\nFrom the Subtitle File\n";
    let subtitle_file = write_subtitle_file(video, "beside", subtitles.as_bytes());
    let track = save_subtitle_file_track(&db, media_file_id, &subtitle_file).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, &media_id).await;
    let (stream, token) = stream_url.rsplit_once("/main.m3u8?token=").unwrap();

    let segment = browser
        .get(&format!("{stream}/subtitles/{track}/0.vtt?token={token}"))
        .await;

    assert_eq!(segment.status, StatusCode::OK, "{segment:?}");
    let webvtt = segment.body.as_str().unwrap();
    assert!(webvtt.contains("From the Subtitle File"), "{webvtt}");
}

#[database_test]
async fn streams_a_subtitle_file_that_is_not_utf_8(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let video = videos::with_subtitles();
    let (media_file_id, media_id) = save_video(&db, video, 30).await;
    // A French SRT in Windows-1252, as OpenSubtitles and Bazarr hand them out
    let cues = b"1\n00:00:00,000 --> 00:00:02,000\nVoil\xe0 l'\xe9t\xe9\n";
    let subtitle_file = write_subtitle_file(video, "latin1", cues);
    let track = save_subtitle_file_track(&db, media_file_id, &subtitle_file).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, &media_id).await;
    let (stream, token) = stream_url.rsplit_once("/main.m3u8?token=").unwrap();

    let segment = browser
        .get(&format!("{stream}/subtitles/{track}/0.vtt?token={token}"))
        .await;

    assert_eq!(segment.status, StatusCode::OK, "{segment:?}");
    let webvtt = segment.body.as_str().unwrap();
    assert!(webvtt.contains("Voil\u{e0} l'\u{e9}t\u{e9}"), "{webvtt}");
}

#[database_test]
async fn cuts_a_text_track_into_two_minute_segments(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let video = videos::with_subtitles();
    // 5 minutes of video, which its Text Tracks are cut into three 2-minute segments of
    let (media_file_id, media_id) = save_video(&db, video, 300).await;
    // A line in the first 2 minutes, then nothing until the third segment
    let cues = "1\n00:00:01,000 --> 00:00:03,000\nFirst line\n\n\
                2\n00:04:01,000 --> 00:04:03,000\nLate line\n";
    let subtitle_file = write_subtitle_file(video, "spread", cues.as_bytes());
    let track = save_subtitle_file_track(&db, media_file_id, &subtitle_file).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, &media_id).await;
    let (stream, token) = stream_url.rsplit_once("/main.m3u8?token=").unwrap();

    let mut segments = Vec::new();
    for number in 0..3 {
        let segment = browser
            .get(&format!(
                "{stream}/subtitles/{track}/{number}.vtt?token={token}"
            ))
            .await;
        assert_eq!(segment.status, StatusCode::OK, "{segment:?}");
        segments.push(segment.body.as_str().unwrap().to_owned());
    }

    // Each segment holds the cues of its own 2 minutes, not those of the rest of the track
    assert!(segments[0].contains("First line"), "{}", segments[0]);
    assert!(!segments[0].contains("Late line"), "{}", segments[0]);
    assert!(!segments[1].contains("Late line"), "{}", segments[1]);
    assert!(segments[2].contains("Late line"), "{}", segments[2]);
}

#[database_test]
async fn never_streams_a_text_track_that_is_no_choice(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let (media_file_id, media_id) = save_video(&db, videos::with_subtitles(), 30).await;
    // Pictures the Player can't show, and a language it doesn't offer
    let pictures = save_text_track(&db, media_file_id, 2, "hdmv_pgs_subtitle", "en").await;
    let spanish = save_text_track(&db, media_file_id, 3, "subrip", "es").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, &media_id).await;
    let (stream, token) = stream_url.rsplit_once("/main.m3u8?token=").unwrap();

    let master = browser.get(&stream_url).await;
    let mut playlists = Vec::new();
    for track in [&pictures, &spanish] {
        playlists.push(
            browser
                .get(&format!("{stream}/subtitles/{track}.m3u8?token={token}"))
                .await,
        );
    }

    let master = master.body.as_str().unwrap();
    assert!(!master.contains("TYPE=SUBTITLES"), "{master}");
    for playlist in playlists {
        assert_eq!(playlist.status, StatusCode::NOT_FOUND, "{playlist:?}");
    }
}

#[database_test]
async fn answers_a_stream_request_without_a_token_with_a_bad_request(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let (media_file_id, _) = save_video(&db, videos::long_mkv(), 30).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser
        .get(&format!(
            "/api/media-files/{media_file_id}/stream/main.m3u8"
        ))
        .await;

    assert_eq!(response.status, StatusCode::BAD_REQUEST, "{response:?}");
    assert_eq!(response.body["code"], "invalid_request", "{response:?}");
}

#[database_test]
async fn refuses_a_token_of_another_media_file(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let (_, media_id) = save_video(&db, videos::long_mkv(), 30).await;
    let other_source = support::create_filesystem_source(&db, MediaType::Movie).await;
    let other_file = support::create_media_file(&db, other_source, "Other (2001).mkv").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, &media_id).await;
    let (_, token) = stream_url.split_once("?token=").unwrap();

    let response = browser
        .get(&format!(
            "/api/media-files/{other_file}/stream/main.m3u8?token={token}",
        ))
        .await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{response:?}");
}

#[database_test]
async fn refuses_a_token_whose_session_signed_out(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let (_, media_id) = save_video(&db, videos::long_mkv(), 30).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, &media_id).await;

    browser.post_without_body("/api/auth/logout").await;
    let response = browser.get(&stream_url).await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{response:?}");
}

#[database_test]
async fn answers_not_found_for_a_file_no_stream_has(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let (_, media_id) = save_video(&db, videos::long_mkv(), 30).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, &media_id).await;
    let (stream, token) = stream_url.rsplit_once("/main.m3u8?token=").unwrap();

    let response = browser
        .get(&format!("{stream}/subtitles/nothing.vtt?token={token}"))
        .await;

    assert_eq!(response.status, StatusCode::NOT_FOUND, "{response:?}");
}
