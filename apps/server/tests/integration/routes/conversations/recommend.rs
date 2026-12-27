//! `POST /api/conversations`, which recommends a Content and starts a Conversation.

use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club::domain::contents::ContentType;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn starts_a_conversation_in_the_recipients_inbox(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let remy = support::create_user(&db, "remy").await;
    let content_id =
        support::create_content(&db, ContentType::Movie, "9000001", "Adélie", None).await;
    let mut ada_browser = Client::new(&db).await;
    ada_browser.sign_in(&ada).await;
    let mut remy_browser = Client::new(&db).await;
    remy_browser.sign_in(&remy).await;

    let response = ada_browser
        .post(
            "/api/conversations",
            json!({ "content_id": content_id, "recipient_ids": [remy.id], "text": "  " }),
        )
        .await;

    assert_eq!(response.status, StatusCode::CREATED, "{response:?}");
    let inbox = remy_browser.get("/api/conversations").await;
    assert_eq!(inbox.body[0]["id"], response.body["id"]);
    assert_eq!(inbox.body[0]["content"]["title"], "Adélie");
    assert_eq!(inbox.body[0]["content"]["content_type"], "movie");
    assert_eq!(inbox.body[0]["recommendation"]["text"], json!(null));
    assert_eq!(inbox.body[0]["recommendation"]["author"]["username"], "ada");
    assert_eq!(inbox.body[0]["unread_message_count"], 1);
    let unread = remy_browser.get("/api/conversations/unread-count").await;
    assert_eq!(unread.body, json!({ "count": 1 }));
}

#[database_test]
async fn refuses_a_recommendation_without_another_recipient(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let content_id =
        support::create_content(&db, ContentType::Movie, "9000001", "Adélie", None).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    let response = browser
        .post(
            "/api/conversations",
            json!({ "content_id": content_id, "recipient_ids": [ada.id] }),
        )
        .await;

    assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(response.body["code"], "no_recipients");
}

#[database_test]
async fn refuses_an_unknown_recipient(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let content_id =
        support::create_content(&db, ContentType::Movie, "9000001", "Adélie", None).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    let response = browser
        .post(
            "/api/conversations",
            json!({
                "content_id": content_id,
                "recipient_ids": ["01a1f51d-b4d0-7612-b428-7d695b6a08c4"],
            }),
        )
        .await;

    assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(response.body["code"], "unknown_recipient");
}

#[database_test]
async fn refuses_text_longer_than_2000_characters(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let remy = support::create_user(&db, "remy").await;
    let content_id =
        support::create_content(&db, ContentType::Movie, "9000001", "Adélie", None).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    let response = browser
        .post(
            "/api/conversations",
            json!({ "content_id": content_id, "recipient_ids": [remy.id], "text": "a".repeat(2_001) }),
        )
        .await;

    assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(response.body["code"], "text_too_long");
    assert_eq!(response.body["max"], 2_000);
}

#[database_test]
async fn answers_not_found_for_an_unknown_content(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let remy = support::create_user(&db, "remy").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    let response = browser
        .post(
            "/api/conversations",
            json!({
                "content_id": "01a1f51d-b4d0-7612-b428-7d695b6a08c4",
                "recipient_ids": [remy.id],
            }),
        )
        .await;

    assert_eq!(response.status, StatusCode::NOT_FOUND);
    assert_eq!(response.body["code"], "content_not_found");
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut client = Client::new(&db).await;

    let recommend = client.post("/api/conversations", json!({})).await;
    let inbox = client.get("/api/conversations").await;
    let unread = client.get("/api/conversations/unread-count").await;
    let recipients = client.get("/api/conversations/recipients").await;

    assert_eq!(recommend.status, StatusCode::UNAUTHORIZED);
    assert_eq!(inbox.status, StatusCode::UNAUTHORIZED);
    assert_eq!(unread.status, StatusCode::UNAUTHORIZED);
    assert_eq!(recipients.status, StatusCode::UNAUTHORIZED);
}
