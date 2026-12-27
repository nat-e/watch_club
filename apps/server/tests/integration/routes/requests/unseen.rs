//! The count of the signed-in User's Unseen Content Requests, and `POST /api/me/requests/seen`,
//! which clears it.

use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club::domain::{contents::ContentType, requests, sources::servarr::ServarrAppKind};
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn counts_the_requests_until_the_user_sees_them_then_once_they_complete(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let content_id =
        support::create_content(&db, ContentType::Movie, "9000001", "Adélie", None).await;
    support::create_unreachable_app_source(&db, ServarrAppKind::Radarr).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    browser
        .put(&format!("/api/me/requests/{content_id}"), json!(null))
        .await;

    let requested = browser.get("/api/me/requests/unseen-count").await;
    let seen = browser.post_without_body("/api/me/requests/seen").await;
    let after_seen = browser.get("/api/me/requests/unseen-count").await;
    support::add_to_library(&db, content_id).await;
    support::finish_download(&db, content_id).await;
    requests::sync_content_requests_with_sources(&support::app_context(&db).await)
        .await
        .unwrap();
    let completed = browser.get("/api/me/requests/unseen-count").await;

    assert_eq!(requested.status, StatusCode::OK, "{requested:?}");
    assert_eq!(requested.body, json!({ "count": 1 }));
    assert_eq!(seen.status, StatusCode::NO_CONTENT, "{seen:?}");
    assert_eq!(after_seen.body, json!({ "count": 0 }));
    assert_eq!(completed.body, json!({ "count": 1 }));
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut client = Client::new(&db).await;

    let count = client.get("/api/me/requests/unseen-count").await;
    let seen = client.post_without_body("/api/me/requests/seen").await;

    assert_eq!(count.status, StatusCode::UNAUTHORIZED);
    assert_eq!(seen.status, StatusCode::UNAUTHORIZED);
}
