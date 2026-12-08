//! The count of the signed-in User's Ready Unseen Content Requests, and `POST
//! /api/me/requests/seen`, which clears it.

use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club::domain::{contents::ContentType, requests};
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn counts_the_completed_requests_until_the_user_sees_them(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let content_id = support::create_content(&db, ContentType::Movie, "194", "Amélie", None).await;
    requests::request_content(&db, user.id, content_id)
        .await
        .unwrap();
    support::add_movie_to_library(&db, content_id).await;
    requests::refresh(&db, &support::encryption_key(), &support::http_client())
        .await
        .unwrap();
    let mut browser = Client::new(&db);
    browser.sign_in(&user).await;

    let before = browser.get("/api/me/requests/ready-unseen-count").await;
    let seen = browser.post_without_body("/api/me/requests/seen").await;
    let after = browser.get("/api/me/requests/ready-unseen-count").await;

    assert_eq!(before.status, StatusCode::OK, "{before:?}");
    assert_eq!(before.body, json!({ "count": 1 }));
    assert_eq!(seen.status, StatusCode::NO_CONTENT, "{seen:?}");
    assert_eq!(after.body, json!({ "count": 0 }));
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut client = Client::new(&db);

    let count = client.get("/api/me/requests/ready-unseen-count").await;
    let seen = client.post_without_body("/api/me/requests/seen").await;

    assert_eq!(count.status, StatusCode::UNAUTHORIZED);
    assert_eq!(seen.status, StatusCode::UNAUTHORIZED);
}
