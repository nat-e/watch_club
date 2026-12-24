//! `PUT` and `DELETE /api/me/profile-picture`.

use axum::http::StatusCode;
use serde_json::Value;
use sqlx::PgPool;
use watch_club_test_macros::database_test;

use crate::support::{self, Client, images};

const PATH: &str = "/api/me/profile-picture";

#[database_test]
async fn saves_and_removes_the_users_picture(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let saved = browser
        .put_bytes(PATH, images::png(&images::plain(images::RED)))
        .await;
    let me = browser.get("/api/me").await;
    let removed = browser.delete(PATH).await;
    let removed_again = browser.delete(PATH).await;

    assert_eq!(saved.status, StatusCode::OK, "{saved:?}");
    assert!(saved.body["profile_picture_id"].is_string());
    assert_eq!(saved.body["username"], "ada");
    assert_eq!(me.body, saved.body);
    assert_eq!(removed.status, StatusCode::OK, "{removed:?}");
    assert_eq!(removed.body["profile_picture_id"], Value::Null);
    assert_eq!(removed_again.status, StatusCode::OK, "{removed_again:?}");
    assert_eq!(removed_again.body, removed.body);
}

#[database_test]
async fn says_when_it_cannot_read_the_image(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    for upload in [
        Vec::new(),
        b"Not an image".to_vec(),
        images::webp_with_oversized_chunk(&images::plain(images::RED), *b"EXIF"),
        images::animated_webp_with_oversized_chunk(&images::plain(images::RED), *b"ICCP"),
        images::webp_with_nested_frames(&images::plain(images::RED)),
    ] {
        let response = browser.put_bytes(PATH, upload).await;

        assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(response.body["code"], "unreadable_image");
    }
}

#[database_test]
async fn refuses_an_image_over_2_mb_and_keeps_the_picture(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let image = images::png(&images::plain(images::RED));
    let saved = browser.put_bytes(PATH, image.clone()).await;
    let mut too_large = image;
    too_large.resize(2 * 1024 * 1024 + 1, 0);

    let response = browser.put_bytes(PATH, too_large).await;

    assert_eq!(response.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(response.body["code"], "payload_too_large");
    assert_eq!(browser.get("/api/me").await.body, saved.body);
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut visitor = Client::new(&db).await;

    let saved = visitor
        .put_bytes(PATH, images::png(&images::plain(images::RED)))
        .await;
    let removed = visitor.delete(PATH).await;

    assert_eq!(saved.status, StatusCode::UNAUTHORIZED);
    assert_eq!(removed.status, StatusCode::UNAUTHORIZED);
}
