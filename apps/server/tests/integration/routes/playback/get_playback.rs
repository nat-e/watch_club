use axum::http::StatusCode;
use sqlx::PgPool;
use watch_club::domain::contents::{ContentType, MediaType};
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn returns_the_media_file_of_a_movie_with_its_stream_url(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
    let movie_id =
        support::create_content(&db, ContentType::Movie, "194", "Amélie", Some("2001-04-25")).await;
    let media_id = support::media_ids(&db, movie_id).await[0];
    let media_file_id =
        support::create_media_file(&db, source_id, "Amélie (2001)/Amélie (2001).mkv").await;
    support::hold_part(&db, media_file_id, media_id, 1).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser
        .get(&format!("/api/media/{media_id}/playback"))
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(response.body["content"]["title"], "Amélie");
    assert_eq!(response.body["content"]["content_type"], "movie");
    assert_eq!(response.body["media"]["id"], media_id.to_string());
    assert_eq!(response.body["previous_media_id"], serde_json::Value::Null);
    let media_files = response.body["media_files"].as_array().unwrap();
    assert_eq!(media_files.len(), 1);
    assert_eq!(media_files[0]["media_file_id"], media_file_id.to_string());
    assert_eq!(media_files[0]["parts"][0]["number"], 1);
    let stream_url = media_files[0]["stream_url"].as_str().unwrap();
    assert!(
        stream_url.starts_with(&format!(
            "/api/media-files/{media_file_id}/stream/main.m3u8?token="
        )),
        "{stream_url}",
    );
}

#[database_test]
async fn plays_the_copy_that_holds_the_most_parts(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let source_id = support::create_filesystem_source(&db, MediaType::SportsEvent).await;
    let event_id = support::create_content(
        &db,
        ContentType::SportsEvent,
        "ufc-300",
        "UFC 300",
        Some("2024-04-13"),
    )
    .await;
    let media_id = support::media_ids(&db, event_id).await[0];
    let whole_event = support::create_media_file(&db, source_id, "UFC 300/UFC 300.mkv").await;
    support::hold_part(&db, whole_event, media_id, 1).await;
    support::hold_part(&db, whole_event, media_id, 2).await;
    let prelims = support::create_media_file(&db, source_id, "UFC 300/UFC 300 - Prelims.mkv").await;
    support::hold_part(&db, prelims, media_id, 1).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser
        .get(&format!("/api/media/{media_id}/playback"))
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    let media_files = response.body["media_files"].as_array().unwrap();
    assert_eq!(media_files.len(), 1, "{media_files:?}");
    assert_eq!(media_files[0]["media_file_id"], whole_event.to_string());
    assert_eq!(media_files[0]["parts"].as_array().unwrap().len(), 2);
}

#[database_test]
async fn answers_not_found_for_a_media_without_a_media_file(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let movie_id =
        support::create_content(&db, ContentType::Movie, "194", "Amélie", Some("2001-04-25")).await;
    let media_id = support::media_ids(&db, movie_id).await[0];
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser
        .get(&format!("/api/media/{media_id}/playback"))
        .await;

    assert_eq!(response.status, StatusCode::NOT_FOUND, "{response:?}");
    assert_eq!(response.body["code"], "not_in_library");
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = Client::new(&db).await;

    let response = browser
        .get("/api/media/01a1f51d-b4d0-7612-b428-7d695b6a08c4/playback")
        .await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{response:?}");
}
