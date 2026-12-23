use std::fmt::Display;

use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club::domain::contents::{ContentType, MediaType};
use watch_club_test_macros::database_test;

use crate::support::{self, Client, Response};

/// Reports the position from the Player with this ID.
async fn record_position(
    browser: &mut Client,
    screen_id: &str,
    media_file_id: impl Display,
    position_seconds: Value,
) -> Response {
    let position = json!({
        "screen_id": screen_id,
        "media_file_id": media_file_id.to_string(),
        "position_seconds": position_seconds,
    });
    browser
        .put("/api/me/playback-session/position", position)
        .await
}

#[database_test]
async fn saves_a_position_that_the_playback_and_the_progress_then_show(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let movie =
        support::create_content(&db, ContentType::Movie, "9000101", "Example Movie", None).await;
    let media_id = support::media_ids(&db, movie).await[0];
    let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
    let media_file_id = support::create_media_file(&db, source_id, "Example Movie.mkv").await;
    support::hold_part(&db, media_file_id, media_id, 1).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    support::play(&mut browser, support::PHONE, media_file_id).await;
    // 30 minutes and a half second into a video of 2 hours
    let saved = record_position(&mut browser, support::PHONE, media_file_id, json!(1800.5)).await;
    let played = support::play(&mut browser, support::PHONE, media_file_id).await;
    let by_media = browser
        .get(&format!("/api/contents/{movie}/watch-progress"))
        .await;

    assert_eq!(saved.status, StatusCode::NO_CONTENT, "{saved:?}");
    assert_eq!(played.body["playback"]["start_seconds"], 1800.5);
    assert_eq!(
        by_media.body,
        json!({ media_id.to_string(): { "is_watched": false, "percent": 25 } }),
    );
}

#[database_test]
async fn refuses_a_position_that_isnt_one(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
    let media_file_id = support::create_media_file(&db, source_id, "Example Movie.mkv").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    for position in [json!(-1), json!(1e300), Value::Null] {
        let response = record_position(&mut browser, support::PHONE, media_file_id, position).await;

        assert_eq!(response.status, StatusCode::BAD_REQUEST, "{response:?}");
        assert_eq!(response.body["code"], "invalid_request");
    }
}

#[database_test]
async fn answers_not_found_for_a_file_that_plays_no_media(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
    let unmatched = support::create_media_file(&db, source_id, "Unknown.mkv").await;
    let book =
        support::create_content(&db, ContentType::Book, "9000102", "Example Book", None).await;
    let ebook = support::media_ids(&db, book).await[0];
    let ebook_file = support::create_ebook_file(&db, source_id, "Example Book.epub").await;
    support::hold_part(&db, ebook_file, ebook, 1).await;
    let movie =
        support::create_content(&db, ContentType::Movie, "9000001", "Example Movie", None).await;
    let media_id = support::add_to_library(&db, movie).await;
    let playing = support::media_file_of(&db, media_id).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;
    support::play(&mut browser, support::PHONE, playing).await;

    for media_file_id in [
        unmatched.to_string(),
        ebook_file.to_string(),
        "01a1f51d-b4d0-7612-b428-7d695b6a08c4".to_owned(),
    ] {
        let response =
            record_position(&mut browser, support::PHONE, media_file_id, json!(10)).await;

        assert_eq!(response.status, StatusCode::NOT_FOUND, "{response:?}");
        assert_eq!(response.body["code"], "not_found");
    }
}

#[database_test]
async fn refuses_a_position_from_a_player_that_isnt_the_screen(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let movie =
        support::create_content(&db, ContentType::Movie, "9000001", "Example Movie", None).await;
    let media_id = support::media_ids(&db, movie).await[0];
    let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
    let media_file_id = support::create_media_file(&db, source_id, "Example Movie.mkv").await;
    support::hold_part(&db, media_file_id, media_id, 1).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    let before_playing =
        record_position(&mut browser, support::PHONE, media_file_id, json!(60)).await;
    support::play(&mut browser, support::PHONE, media_file_id).await;
    support::play(&mut browser, support::LAPTOP, media_file_id).await;
    let once_elsewhere =
        record_position(&mut browser, support::PHONE, media_file_id, json!(60)).await;
    let by_media = browser
        .get(&format!("/api/contents/{movie}/watch-progress"))
        .await;

    for refused in [before_playing, once_elsewhere] {
        assert_eq!(refused.status, StatusCode::CONFLICT, "{refused:?}");
        assert_eq!(refused.body["code"], "playing_elsewhere");
    }
    assert_eq!(by_media.body, json!({}));
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = Client::new(&db).await;

    let media_file_id = "01a1f51d-b4d0-7612-b428-7d695b6a08c4";
    let response = record_position(&mut browser, support::PHONE, media_file_id, json!(10)).await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{response:?}");
}
