use axum::http::StatusCode;
use sqlx::PgPool;
use watch_club::domain::{
    contents::{ContentType, MediaType},
    library::media_files::MediaFileId,
    sources::SourceId,
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client, videos};

/// Saves a Media File of the test's video, 30 seconds long, with one Audio Track and the Keyframes
/// ffmpeg wrote it with, and returns the ID and the Media it holds the only Part of.
async fn save_video(db: &watch_club::db::Pool) -> (MediaFileId, String) {
    let video = videos::long_mkv();
    let folder = video.parent().unwrap().to_string_lossy().into_owned();
    let name = video.file_name().unwrap().to_string_lossy().into_owned();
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
        VALUES ($1, $2, 400000, now(), now(), 'matroska,webm', interval '30 seconds', 100000,
            ARRAY[0, 10, 20], ARRAY[1000, 1000, 1000])
        RETURNING id AS "id: MediaFileId"
        "#,
        source_id as SourceId,
        name,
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
    let (_, media_id) = save_video(&db).await;
    let mut browser = Client::new(&db);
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
async fn refuses_a_stream_request_without_a_token(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let (media_file_id, _) = save_video(&db).await;
    let mut browser = Client::new(&db);
    browser.sign_in(&user).await;

    let response = browser
        .get(&format!(
            "/api/media-files/{media_file_id}/stream/main.m3u8"
        ))
        .await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{response:?}");
}

#[database_test]
async fn refuses_a_token_of_another_media_file(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let (_, media_id) = save_video(&db).await;
    let other_source = support::create_filesystem_source(&db, MediaType::Movie).await;
    let other_file = support::create_media_file(&db, other_source, "Other (2001).mkv").await;
    let mut browser = Client::new(&db);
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
    let (_, media_id) = save_video(&db).await;
    let mut browser = Client::new(&db);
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
    let (_, media_id) = save_video(&db).await;
    let mut browser = Client::new(&db);
    browser.sign_in(&user).await;
    let stream_url = stream_url(&mut browser, &media_id).await;
    let (stream, token) = stream_url.rsplit_once("/main.m3u8?token=").unwrap();

    let response = browser
        .get(&format!("{stream}/subtitles/nothing.vtt?token={token}"))
        .await;

    assert_eq!(response.status, StatusCode::NOT_FOUND, "{response:?}");
}
