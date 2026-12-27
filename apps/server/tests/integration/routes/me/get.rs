use axum::http::{StatusCode, header::WWW_AUTHENTICATE};
use serde_json::json;
use sqlx::PgPool;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn returns_the_signed_in_user(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser.get("/api/me").await;

    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(
        response.body,
        json!({
            "id": user.id,
            "username": "ada", "profile_picture_id": null,
            "preferences": {
                "locale": "en-US",
                "audio_language": "original",
                "subtitle_language": "en",
                "languages_without_subtitles": ["en"],
                "prefers_sdh": false,
            },
            "is_instance_administrator": false,
        })
    );
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let response = Client::new(&db).await.get("/api/me").await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    assert_eq!(response.headers[WWW_AUTHENTICATE], "Bearer");
    assert_eq!(response.body["code"], "unauthorized");
}

#[database_test]
async fn refuses_requests_once_the_session_expired(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    support::expire_sessions(&db, user.id).await;

    let response = browser.get("/api/me").await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}
