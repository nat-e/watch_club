use std::{path::Path, process::Command};

use axum::http::StatusCode;
use sqlx::PgPool;
use watch_club::domain::{
    contents::{ContentType, MediaType},
    library::media_files::MediaFileId,
    sources::SourceId,
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client, videos};

/// Saves a Media File of the video, this many seconds long, with one Audio Track and a Keyframe
/// every 10 seconds, and returns the ID and the Media it holds the only Part of.
async fn save_video(
    db: &watch_club::db::Pool,
    video: &Path,
    seconds: i32,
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

    let movie_id =
        support::create_content(db, ContentType::Movie, "194", "Amélie", Some("2001-04-25")).await;
    let media_id = support::media_ids(db, movie_id).await[0];
    support::hold_part(db, media_file_id, media_id, 1).await;
    (media_file_id, media_id.to_string())
}

/// Returns when the segment's first frame shows, in seconds of the stream's timeline, which
/// ffprobe reads from the header and the segment together, as a player does.
fn starts_at(header: &[u8], segment: &[u8]) -> f64 {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("segments");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join(format!("{}-{:p}.mp4", std::process::id(), segment.as_ptr()));
    std::fs::write(&path, [header, segment].concat()).unwrap();

    let output = Command::new("ffprobe")
        .args(["-hide_banner", "-loglevel", "error"])
        .args(["-select_streams", "v:0"])
        .args(["-show_entries", "packet=pts_time", "-of", "csv=p=0"])
        .arg(&path)
        .output()
        .expect("ffprobe runs, as mise installs it");
    std::fs::remove_file(&path).unwrap();
    assert!(output.status.success(), "ffprobe failed");

    let times = String::from_utf8_lossy(&output.stdout);
    let first = times.lines().next().expect("the segment holds frames");
    first.trim_end_matches(',').parse().unwrap()
}

/// How long one AAC frame lasts, in seconds: the 1024 samples at 48 kHz every run's audio starts
/// on
const AAC_FRAME_SECONDS: f64 = 1024.0 / 48_000.0;

/// Returns when a segment's audio starts and ends, in seconds of the stream's timeline: the
/// first packet's time, and where the last one's samples run out, which ffprobe reads from the
/// header and the segment together, as a player does.
fn audio_span(header: &[u8], segment: &[u8]) -> (f64, f64) {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("segments");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join(format!("{}-{:p}.mp4", std::process::id(), segment.as_ptr()));
    std::fs::write(&path, [header, segment].concat()).unwrap();

    let output = Command::new("ffprobe")
        .args(["-hide_banner", "-loglevel", "error"])
        .args(["-select_streams", "a:0"])
        .args([
            "-show_entries",
            "packet=pts_time,duration_time",
            "-of",
            "csv=p=0",
        ])
        .arg(&path)
        .output()
        .expect("ffprobe runs, as mise installs it");
    std::fs::remove_file(&path).unwrap();
    assert!(output.status.success(), "ffprobe failed");

    let packets = String::from_utf8_lossy(&output.stdout);
    let times: Vec<(f64, f64)> = packets
        .lines()
        .filter_map(|line| line.trim_end_matches(',').split_once(','))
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

#[database_test]
async fn joins_the_audio_segments_of_two_runs(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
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
