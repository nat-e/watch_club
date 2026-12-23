use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club::domain::contents::{ContentType, MediaType};
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

const PATH: &str = "/api/me/playback-session/cast";

/// Returns what a Player sends to cast.
fn cast_body(media_id: &str, media_file_id: &str, position_seconds: f64) -> Value {
    json!({
        "screen_id": support::PHONE,
        "tv_name": "Living Room",
        "media_id": media_id,
        "media_file_id": media_file_id,
        "position_seconds": position_seconds,
        "is_paused": false,
        "tracks": null,
        "quality": null,
    })
}

#[database_test]
async fn casts_only_what_the_player_plays(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let movie = support::create_content(&db, ContentType::Movie, "9000001", "Adélie", None).await;
    let media_id = support::media_ids(&db, movie).await[0];
    let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
    let media_file_id = support::create_media_file(&db, source_id, "Adélie.mkv").await;
    support::hold_part(&db, media_file_id, media_id, 1).await;
    support::create_tracks(&db, media_file_id, 1080, &["fr"], &[]).await;
    let unmatched = support::create_media_file(&db, source_id, "Unknown.mkv").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;
    let media_id = media_id.to_string();
    let playing = cast_body(&media_id, &media_file_id.to_string(), 60.0);

    let before_playing = browser.post(PATH, playing.clone()).await;
    support::play(&mut browser, support::PHONE, &media_id).await;
    let while_playing = browser.post(PATH, playing).await;
    let another_file = browser
        .post(PATH, cast_body(&media_id, &unmatched.to_string(), 60.0))
        .await;
    let nowhere = browser
        .post(PATH, cast_body(&media_id, &media_file_id.to_string(), -1.0))
        .await;

    assert_eq!(before_playing.status, StatusCode::CONFLICT);
    assert_eq!(before_playing.body["code"], "playing_elsewhere");
    assert_eq!(while_playing.status, StatusCode::OK, "{while_playing:?}");
    assert!(while_playing.body["token"].is_string());
    assert_eq!(another_file.status, StatusCode::NOT_FOUND);
    assert_eq!(another_file.body["code"], "not_found");
    assert_eq!(nowhere.status, StatusCode::BAD_REQUEST);
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let id = "01a1f51d-b4d0-7612-b428-7d695b6a08c4";

    let response = Client::new(&db)
        .await
        .post(PATH, cast_body(id, id, 0.0))
        .await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{response:?}");
}
