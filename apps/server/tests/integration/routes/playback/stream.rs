use std::{
    fs::File,
    io::Write,
    path::Path,
    process::Command,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, SystemTime},
};

use axum::http::StatusCode;
use sqlx::PgPool;
use watch_club::{
    AppContext,
    domain::{
        contents::{ContentType, MediaType},
        library::media_files::{ImportScope, MediaFileId},
        playback::Streams,
        sources::{self, SourceId, media_imports},
    },
    utils::filesystem::AbsoluteFolder,
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client, FakeTmdb, videos};

/// Saves a Media File of the video, this many seconds long, with one Audio Track and a Keyframe
/// every 10 seconds, which holds the whole of a Movie, and returns its ID.
async fn save_video(db: &watch_club::db::Pool, video: &Path, seconds: u32) -> MediaFileId {
    // Each Movie has its own, as a test can save two
    static NEXT_TMDB_ID: AtomicU32 = AtomicU32::new(9_000_001);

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

    let tmdb_id = NEXT_TMDB_ID.fetch_add(1, Ordering::Relaxed);
    let movie_id = support::create_content(
        db,
        ContentType::Movie,
        &tmdb_id.to_string(),
        "Adélie",
        Some("2003-10-08"),
    )
    .await;
    let media_id = support::media_ids(db, movie_id).await[0];
    support::hold_part(db, media_file_id, media_id, 1).await;
    media_file_id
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
    language: &str,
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
        VALUES ($1, $2, 0, 'subrip', $3, false, false, false)
        RETURNING id
        "#,
        media_file_id as MediaFileId,
        subtitle_file_id,
        language,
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

/// Returns when the audio or the video of a segment starts and ends, in seconds of the stream's
/// timeline: the first time of its packets, and when the last one runs out.
fn time_span(header: &[u8], segment: &[u8]) -> (f64, f64) {
    let packets = probe_packets(
        header,
        segment,
        &["-show_entries", "packet=pts_time,duration_time"],
    );

    // Re-encoded video isn't in the order it shows
    packets
        .iter()
        .filter_map(|line| line.split_once(','))
        .map(|(start, duration)| {
            let start: f64 = start.parse().unwrap();
            (start, start + duration.parse::<f64>().unwrap())
        })
        .reduce(|(start, end), (next_start, next_end)| (start.min(next_start), end.max(next_end)))
        .expect("the segment holds packets")
}

/// Returns the ID of the Video Track that the master playlist lists first.
fn first_video_track(master: &str) -> &str {
    let (_, after) = master.split_once("\nvideo/").unwrap();
    after.split_once('/').unwrap().0
}

/// Returns the folder of a stream, which its files are under, and its token.
fn split_stream_url(stream_url: &str) -> (&str, &str) {
    let (stream, query) = stream_url.split_once("/main.m3u8?token=").unwrap();
    // The tracks that it starts on follow
    (stream, query.split('&').next().unwrap())
}

/// Returns the stream URL of the Media File, which carries the User's stream token.
async fn stream_url(browser: &mut Client, media_file_id: MediaFileId) -> String {
    let played = support::play(browser, support::PHONE, media_file_id).await;
    assert_eq!(played.status, StatusCode::OK, "{played:?}");
    played.body["playback"]["stream_url"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Returns the URL of the first segment of the Media File's Original video.
async fn first_video_segment(browser: &mut Client, media_file_id: MediaFileId) -> String {
    let stream_url = stream_url(browser, media_file_id).await;
    let (stream, token) = split_stream_url(&stream_url);
    let master = browser.get(&stream_url).await;
    let video_track = first_video_track(master.body.as_str().unwrap());
    format!("{stream}/video/{video_track}/original/0.m4s?token={token}")
}

#[database_test]
async fn streams_a_media_file_from_its_master_playlist_to_its_segments(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let media_file_id = save_video(&db, videos::long_mkv(), 30).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, media_file_id).await;
    let (stream, token) = split_stream_url(&stream_url);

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
async fn streams_a_video_whose_end_is_damaged_up_to_its_last_frame(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let context = support::app_context_with(&db, tmdb.metadata_providers()).await;
    // Imported, as only reading its frames says where they stop
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("Adélie (2003) {tmdb-9000001}.mkv");
    std::fs::copy(videos::zeroed_end_mkv(), &path).unwrap();
    let an_hour_ago = SystemTime::now() - Duration::from_hours(1);
    let file = File::options().write(true).open(&path).unwrap();
    file.set_modified(an_hour_ago).unwrap();
    let folder = AbsoluteFolder::parse(folder.path().to_str().unwrap())
        .await
        .unwrap();
    let source = sources::filesystem::create(&context, MediaType::Movie, folder)
        .await
        .unwrap();
    media_imports::run(&context, source.id(), ImportScope::NewAndChanged)
        .await
        .unwrap();
    let video = sqlx::query!(
        r#"
        SELECT id AS "id: MediaFileId", extract(epoch FROM duration)::float8 AS "seconds!"
        FROM media_files
        "#
    )
    .fetch_one(&db)
    .await
    .unwrap();
    let user = support::create_user(&db, "ada").await;
    let mut browser = Client::with_context(context);
    browser.sign_in(&user).await;

    let first_segment_url = first_video_segment(&mut browser, video.id).await;
    let playlist_url = first_segment_url.replace("/0.m4s", ".m3u8");
    let playlist = browser.get(&playlist_url).await;
    let segment_count = playlist.body.as_str().unwrap().matches(".m4s?").count();
    let last_segment_url =
        first_segment_url.replace("/0.m4s", &format!("/{}.m4s", segment_count - 1));
    let last_segment = browser.get(&last_segment_url).await;

    assert_eq!(last_segment.status, StatusCode::OK, "{last_segment:?}");
    let header = browser
        .get(&first_segment_url.replace("/0.m4s", "/init.mp4"))
        .await;
    let (_, ends_at) = time_span(&header.bytes, &last_segment.bytes);
    let ends_at = ends_at - STREAM_TIME_OFFSET;
    assert!(
        (ends_at - video.seconds).abs() < 0.2,
        "{ends_at} of {}",
        video.seconds
    );
}

#[database_test]
async fn streams_the_lower_qualities_of_a_1080p_original(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let media_file_id = save_video(&db, videos::long_mkv(), 30).await;
    save_a_1080p_video_track(&db, media_file_id).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, media_file_id).await;
    let (stream, token) = split_stream_url(&stream_url);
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
        master.contains("BANDWIDTH=1346110,AVERAGE-BANDWIDTH=1148425,RESOLUTION=854x480"),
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
    let media_file_id = save_video(&db, videos::starts_late_mkv(), 30).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, media_file_id).await;
    let (stream, token) = split_stream_url(&stream_url);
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
    let media_file_id = save_video(&db, videos::two_runs_ac3_mkv(), 130).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, media_file_id).await;
    let (stream, token) = split_stream_url(&stream_url);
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
    let (from_the_start, _) = time_span(&header.bytes, &first.bytes);
    let (starts, _) = time_span(&header.bytes, &after_a_seek.bytes);
    let frames = (starts - from_the_start) / AAC_FRAME_SECONDS;
    assert!(
        (frames - frames.round()).abs() < 0.05,
        "the two runs' frames sit {} frames apart",
        frames - frames.round(),
    );

    // So the segment of one run starts on the sample where the segment before it, of another
    // run, runs out, give or take the rounding of the times ffprobe reads
    let (_, ends) = time_span(&header.bytes, &before_it.bytes);
    assert!(
        (starts - ends).abs() < 0.0001,
        "the segments of two runs leave {} ms between them",
        (starts - ends) * 1000.0,
    );
}

#[database_test]
async fn joins_the_video_segments_of_two_runs(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let media_file_id = save_video(&db, videos::two_runs_ac3_mkv(), 130).await;
    save_a_1080p_video_track(&db, media_file_id).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, media_file_id).await;
    let (stream, token) = split_stream_url(&stream_url);
    let master = browser.get(&stream_url).await;
    let video_track = first_video_track(master.body.as_str().unwrap());

    for quality in ["original", "480p"] {
        let folder = format!("{stream}/video/{video_track}/{quality}");

        // The last segment, then the one before it, which only another run makes
        let last = browser.get(&format!("{folder}/12.m4s?token={token}")).await;
        let before_it = browser.get(&format!("{folder}/11.m4s?token={token}")).await;
        let header = browser
            .get(&format!("{folder}/init.mp4?token={token}"))
            .await;

        assert_eq!(last.status, StatusCode::OK, "{last:?}");
        assert_eq!(before_it.status, StatusCode::OK, "{before_it:?}");
        let (_, ends) = time_span(&header.bytes, &before_it.bytes);
        let (starts, _) = time_span(&header.bytes, &last.bytes);
        assert!(
            (starts - ends).abs() < 0.001,
            "the {quality} segments of two runs leave {} ms between them",
            (starts - ends) * 1000.0,
        );
    }
}

#[database_test]
async fn stops_the_ffmpeg_of_what_its_viewer_left(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let folder = tempfile::tempdir().unwrap();
    let left_video = folder.path().join("example-movie.mkv");
    std::fs::copy(videos::two_runs_ac3_mkv(), &left_video).unwrap();
    let left_media_file_id = save_video(&db, &left_video, 130).await;
    let next_media_file_id = save_video(&db, videos::two_runs_ac3_mkv(), 130).await;
    let cache_folder = folder.path().join("cache");
    let mut browser = Client::with_context(AppContext {
        streams: Streams::in_cache_folder(db.clone(), &cache_folder),
        ..support::app_context(&db).await
    });
    browser.sign_in(&user).await;
    let left_segment = first_video_segment(&mut browser, left_media_file_id).await;
    let next_segment = first_video_segment(&mut browser, next_media_file_id).await;
    let is_ffmpeg_running = async || videos::is_in_a_running_command(left_video.to_str().unwrap());

    // ffmpeg reads a file that says nothing, as on a slow disk, and the player gives up
    let _pipe = videos::replace_with_silent_pipe(&left_video);
    tokio::select! {
        response = browser.get(&left_segment) => {
            panic!("ffmpeg made a segment of nothing: {response:?}")
        }
        () = support::wait_until(is_ffmpeg_running) => {}
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(is_ffmpeg_running().await, "the player can ask again");

    // The User plays another video
    let response = browser.get(&next_segment).await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    let has_stopped = async || {
        let runs = std::fs::read_dir(cache_folder.join("streams/runs")).unwrap();
        !is_ffmpeg_running().await && runs.count() == 0
    };
    // Well before the 20 seconds after which the server stops any ffmpeg that makes nothing
    tokio::time::timeout(Duration::from_secs(10), support::wait_until(has_stopped))
        .await
        .expect("the server stops ffmpeg, and deletes what it wrote");
}

#[database_test]
async fn streams_a_text_track_as_webvtt_segments(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let media_file_id = save_video(&db, videos::with_subtitles(), 30).await;
    // Its first subtitle stream, which holds one line at the start of the video
    let track = save_text_track(&db, media_file_id, 2, "subrip", "en").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, media_file_id).await;
    let (stream, token) = split_stream_url(&stream_url);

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
    let media_file_id = save_video(&db, video, 30).await;
    let subtitles = "1\n00:00:00,000 --> 00:00:02,000\nFrom the Subtitle File\n";
    let subtitle_file = write_subtitle_file(video, "beside", subtitles.as_bytes());
    let track = save_subtitle_file_track(&db, media_file_id, &subtitle_file, "en").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, media_file_id).await;
    let (stream, token) = split_stream_url(&stream_url);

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
    let media_file_id = save_video(&db, video, 30).await;
    // A French SRT in Windows-1252, as OpenSubtitles and Bazarr hand them out
    let cues = b"1\n00:00:00,000 --> 00:00:02,000\nVoil\xe0 l'\xe9t\xe9\n";
    let subtitle_file = write_subtitle_file(video, "latin1", cues);
    let track = save_subtitle_file_track(&db, media_file_id, &subtitle_file, "fr").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, media_file_id).await;
    let (stream, token) = split_stream_url(&stream_url);

    let segment = browser
        .get(&format!("{stream}/subtitles/{track}/0.vtt?token={token}"))
        .await;

    assert_eq!(segment.status, StatusCode::OK, "{segment:?}");
    let webvtt = segment.body.as_str().unwrap();
    assert!(webvtt.contains("Voil\u{e0} l'\u{e9}t\u{e9}"), "{webvtt}");
}

#[database_test]
async fn streams_a_polish_subtitle_file_that_is_not_utf_8(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let video = videos::with_subtitles();
    let media_file_id = save_video(&db, video, 30).await;
    // "Zażółć gęślą jaźń", which has every Polish letter but one, in Windows-1250
    let cues = b"1\n00:00:00,000 --> 00:00:02,000\nZa\xbf\xf3\xb3\xe6 g\xea\x9cl\xb9 ja\x9f\xf1\n";
    let subtitle_file = write_subtitle_file(video, "windows-1250", cues);
    let track = save_subtitle_file_track(&db, media_file_id, &subtitle_file, "pl").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, media_file_id).await;
    let (stream, token) = split_stream_url(&stream_url);

    let segment = browser
        .get(&format!("{stream}/subtitles/{track}/0.vtt?token={token}"))
        .await;

    assert_eq!(segment.status, StatusCode::OK, "{segment:?}");
    let webvtt = segment.body.as_str().unwrap();
    assert!(webvtt.contains("Zażółć gęślą jaźń"), "{webvtt}");
}

#[database_test]
async fn cuts_a_text_track_into_two_minute_segments(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let video = videos::with_subtitles();
    // 5 minutes of video, which its Text Tracks are cut into three 2-minute segments of
    let media_file_id = save_video(&db, video, 300).await;
    // A line in the first 2 minutes, then nothing until the third segment
    let cues = "1\n00:00:01,000 --> 00:00:03,000\nFirst line\n\n\
                2\n00:04:01,000 --> 00:04:03,000\nLate line\n";
    let subtitle_file = write_subtitle_file(video, "spread", cues.as_bytes());
    let track = save_subtitle_file_track(&db, media_file_id, &subtitle_file, "en").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, media_file_id).await;
    let (stream, token) = split_stream_url(&stream_url);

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

    // Each segment holds the cues that start in its own 2 minutes, not those of the rest of the track
    assert!(segments[0].contains("First line"), "{}", segments[0]);
    assert!(!segments[0].contains("Late line"), "{}", segments[0]);
    assert!(!segments[1].contains("Late line"), "{}", segments[1]);
    assert!(segments[2].contains("Late line"), "{}", segments[2]);
}

#[database_test]
async fn streams_the_sdh_track_or_the_regular_one_as_each_user_prefers(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let users = [
        (support::create_user(&db, "ada").await, true),
        (support::create_user(&db, "grace").await, false),
    ];
    let media_file_id = save_video(&db, videos::with_subtitles(), 30).await;
    let regular = save_text_track(&db, media_file_id, 2, "subrip", "en").await;
    let sdh = save_text_track(&db, media_file_id, 3, "subrip", "en").await;
    sqlx::query!(
        "UPDATE text_tracks SET is_sdh = true WHERE media_file_id = $1 AND stream_index = 3",
        media_file_id as MediaFileId,
    )
    .execute(&db)
    .await
    .unwrap();

    for (user, prefers_sdh) in users {
        let mut browser = Client::new(&db).await;
        browser.sign_in(&user).await;
        let mut preferences = browser.get("/api/me").await.body["preferences"].clone();
        preferences["prefers_sdh"] = prefers_sdh.into();
        browser.put("/api/me/preferences", preferences).await;
        let stream_url = stream_url(&mut browser, media_file_id).await;
        let (stream, token) = split_stream_url(&stream_url);
        let (offered, left_out) = if prefers_sdh {
            (&sdh, &regular)
        } else {
            (&regular, &sdh)
        };

        let master = browser.get(&stream_url).await;
        let playlist = browser
            .get(&format!("{stream}/subtitles/{offered}.m3u8?token={token}"))
            .await;
        let segment = browser
            .get(&format!("{stream}/subtitles/{offered}/0.vtt?token={token}"))
            .await;

        let master = master.body.as_str().unwrap();
        assert!(master.contains(offered.as_str()), "{master}");
        assert!(!master.contains(left_out.as_str()), "{master}");
        assert_eq!(playlist.status, StatusCode::OK, "{playlist:?}");
        assert_eq!(segment.status, StatusCode::OK, "{segment:?}");
    }
}

#[database_test]
async fn lists_the_forced_track_last_and_starts_on_it_while_subtitles_are_off(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let media_file_id = save_video(&db, videos::with_subtitles(), 30).await;
    // In the audio's language, and before the full subtitles in the file
    let forced = save_text_track(&db, media_file_id, 2, "subrip", "fr").await;
    support::mark_as_forced(&db, &forced).await;
    let full = save_text_track(&db, media_file_id, 3, "subrip", "fr").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, media_file_id).await;
    let (stream, token) = stream_url.rsplit_once("/main.m3u8?token=").unwrap();

    let master = browser.get(&stream_url).await;
    let segment = browser
        .get(&format!("{stream}/subtitles/{forced}/0.vtt?token={token}"))
        .await;

    let master = master.body.as_str().unwrap();
    let subtitles: Vec<&str> = master
        .lines()
        .filter(|line| line.contains("TYPE=SUBTITLES"))
        .collect();
    let [full_line, forced_line] = subtitles[..] else {
        panic!("{master}");
    };
    assert!(full_line.contains(&full), "{full_line}");
    assert!(
        full_line.contains("DEFAULT=NO,AUTOSELECT=NO,URI="),
        "{full_line}"
    );
    assert!(forced_line.contains(&forced), "{forced_line}");
    assert!(
        forced_line.contains(
            "NAME=\"French (forced)\",LANGUAGE=\"fr\",DEFAULT=YES,AUTOSELECT=YES,FORCED=YES"
        ),
        "{forced_line}",
    );
    assert_eq!(segment.status, StatusCode::OK, "{segment:?}");
}

#[database_test]
async fn lets_players_select_the_forced_track_when_it_starts_on_another(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let media_file_id = save_video(&db, videos::with_subtitles(), 30).await;
    // The User reads English subtitles over French audio, which has forced ones
    save_text_track(&db, media_file_id, 2, "subrip", "en").await;
    let forced = save_text_track(&db, media_file_id, 3, "subrip", "fr").await;
    support::mark_as_forced(&db, &forced).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let master = browser
        .get(&stream_url(&mut browser.clone(), media_file_id).await)
        .await;

    let master = master.body.as_str().unwrap();
    let forced_line = master.lines().find(|line| line.contains(&forced)).unwrap();
    assert!(
        forced_line.contains("DEFAULT=NO,AUTOSELECT=YES,FORCED=YES"),
        "{master}"
    );
}

#[database_test]
async fn never_streams_a_text_track_that_is_no_choice(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let media_file_id = save_video(&db, videos::with_subtitles(), 30).await;
    // Pictures the Player can't show, and a language it doesn't offer
    let pictures = save_text_track(&db, media_file_id, 2, "hdmv_pgs_subtitle", "en").await;
    let spanish = save_text_track(&db, media_file_id, 3, "subrip", "es").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, media_file_id).await;
    let (stream, token) = split_stream_url(&stream_url);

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
    let media_file_id = save_video(&db, videos::long_mkv(), 30).await;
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
    let media_file_id = save_video(&db, videos::long_mkv(), 30).await;
    let other_source = support::create_filesystem_source(&db, MediaType::Movie).await;
    let other_file = support::create_media_file(&db, other_source, "Other (2003).mkv").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, media_file_id).await;
    let (_, token) = split_stream_url(&stream_url);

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
    let media_file_id = save_video(&db, videos::long_mkv(), 30).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, media_file_id).await;

    browser.post_without_body("/api/auth/logout").await;
    let response = browser.get(&stream_url).await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{response:?}");
}

#[database_test]
async fn answers_not_found_for_a_file_no_stream_has(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let media_file_id = save_video(&db, videos::long_mkv(), 30).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, media_file_id).await;
    let (stream, token) = split_stream_url(&stream_url);

    let response = browser
        .get(&format!("{stream}/subtitles/nothing.vtt?token={token}"))
        .await;

    assert_eq!(response.status, StatusCode::NOT_FOUND, "{response:?}");
}

#[database_test]
async fn lists_the_qualities_a_chromecast_plays_or_the_one_it_asks_for(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let media_file_id = save_video(&db, videos::long_mkv(), 30).await;
    save_a_1080p_video_track(&db, media_file_id).await;
    // An AV1 Original, whose codecs WatchClub can't name
    sqlx::query!(
        "UPDATE video_tracks SET codec = 'av1', profile = 'Main' WHERE media_file_id = $1",
        media_file_id as MediaFileId,
    )
    .execute(&db)
    .await
    .unwrap();
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, media_file_id).await;

    for (query, listed) in [
        ("", vec!["original", "1080p", "720p", "480p"]),
        ("&for_chromecast=true", vec!["1080p", "720p", "480p"]),
        ("&for_chromecast=true&quality=720p", vec!["720p"]),
        // One this file doesn't have
        (
            "&for_chromecast=true&quality=360p",
            vec!["1080p", "720p", "480p"],
        ),
    ] {
        let response = browser.get(&format!("{stream_url}{query}")).await;

        assert_eq!(response.status, StatusCode::OK, "{response:?}");
        let master = response.body.as_str().unwrap();
        let qualities: Vec<_> = master
            .lines()
            .filter(|line| line.starts_with("video/"))
            .filter_map(|line| line.split(".m3u8").next()?.rsplit('/').next())
            .collect();
        assert_eq!(qualities, listed, "{query}");
    }
}

#[database_test]
async fn lets_the_page_of_a_tv_read_the_stream_and_its_errors(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let media_file_id = save_video(&db, videos::long_mkv(), 30).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, media_file_id).await;
    let (stream, token) = split_stream_url(&stream_url);

    for (url, status) in [
        (stream_url.clone(), StatusCode::OK),
        (
            format!("{stream}/nothing.vtt?token={token}"),
            StatusCode::NOT_FOUND,
        ),
        (
            format!("{stream}/main.m3u8?token=wrong"),
            StatusCode::UNAUTHORIZED,
        ),
        (format!("{stream}/main.m3u8"), StatusCode::BAD_REQUEST),
    ] {
        let response = browser.get(&url).await;

        assert_eq!(response.status, status, "{response:?}");
        assert_eq!(response.headers["access-control-allow-origin"], "*");
    }
    // Only the streams, which carry their own token
    let elsewhere = browser.get("/api/me").await;
    assert!(
        !elsewhere
            .headers
            .contains_key("access-control-allow-origin")
    );
}
