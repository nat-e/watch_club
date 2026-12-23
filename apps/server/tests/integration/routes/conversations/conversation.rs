//! A Conversation: `GET /api/conversations/{id}`, posting a Message in it and marking it read.

use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club::domain::contents::ContentType;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

/// Has Ada recommend Adélie to Remy, and returns the Conversation's ID with a browser signed in as
/// each.
async fn recommend_adelie(db: &watch_club::db::Pool) -> (String, Client, Client) {
    let ada = support::create_user(db, "ada").await;
    let remy = support::create_user(db, "remy").await;
    let content_id =
        support::create_content(db, ContentType::Movie, "9000001", "Adélie", None).await;
    let mut ada_browser = Client::new(db).await;
    ada_browser.sign_in(&ada).await;
    let mut remy_browser = Client::new(db).await;
    remy_browser.sign_in(&remy).await;
    let response = ada_browser
        .post(
            "/api/conversations",
            json!({ "content_id": content_id, "recipient_ids": [remy.id], "text": "Watch it" }),
        )
        .await;
    let id = response.body["id"].as_str().unwrap().to_owned();
    (id, ada_browser, remy_browser)
}

#[database_test]
async fn reads_posts_in_and_marks_read_a_conversation(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let (id, mut ada_browser, mut remy_browser) = recommend_adelie(&db).await;

    let opened = remy_browser.get(&format!("/api/conversations/{id}")).await;
    let recommendation_id = opened.body["messages"][0]["id"].clone();
    let marked = remy_browser
        .put(
            &format!("/api/conversations/{id}/read"),
            json!({ "message_id": recommendation_id }),
        )
        .await;
    let posted = remy_browser
        .post(
            &format!("/api/conversations/{id}/messages"),
            json!({ "text": " Thanks! " }),
        )
        .await;

    assert_eq!(opened.status, StatusCode::OK, "{opened:?}");
    assert_eq!(opened.body["read_up_to"], json!(null));
    assert_eq!(opened.body["messages"][0]["text"], "Watch it");
    assert_eq!(opened.body["participants"].as_array().unwrap().len(), 2);
    assert_eq!(marked.status, StatusCode::NO_CONTENT, "{marked:?}");
    assert_eq!(posted.status, StatusCode::CREATED, "{posted:?}");
    assert_eq!(posted.body["text"], "Thanks!");
    assert_eq!(posted.body["author"]["username"], "remy");
    let reopened = remy_browser.get(&format!("/api/conversations/{id}")).await;
    assert_eq!(reopened.body["read_up_to"], posted.body["id"]);
    let ada_unread = ada_browser.get("/api/conversations/unread-count").await;
    assert_eq!(ada_unread.body, json!({ "count": 1 }));
}

#[database_test]
async fn refuses_a_blank_message(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let (id, _, mut remy_browser) = recommend_adelie(&db).await;

    let response = remy_browser
        .post(
            &format!("/api/conversations/{id}/messages"),
            json!({ "text": "  " }),
        )
        .await;

    assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(response.body["code"], "text_empty");
}

#[database_test]
async fn answers_not_found_to_a_user_who_isnt_a_participant(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let (id, mut ada_browser, _) = recommend_adelie(&db).await;
    let recommendation_id = ada_browser
        .get(&format!("/api/conversations/{id}"))
        .await
        .body["messages"][0]["id"]
        .clone();
    let zoe = support::create_user(&db, "zoe").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&zoe).await;

    let opened = browser.get(&format!("/api/conversations/{id}")).await;
    let posted = browser
        .post(
            &format!("/api/conversations/{id}/messages"),
            json!({ "text": "Hi" }),
        )
        .await;
    let marked = browser
        .put(
            &format!("/api/conversations/{id}/read"),
            json!({ "message_id": recommendation_id }),
        )
        .await;
    let unknown = browser
        .get("/api/conversations/01a1f51d-b4d0-7612-b428-7d695b6a08c4")
        .await;

    for response in [opened, posted, marked, unknown] {
        assert_eq!(response.status, StatusCode::NOT_FOUND, "{response:?}");
        assert_eq!(response.body["code"], "not_found");
    }
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let (id, _, _) = recommend_adelie(&db).await;
    let mut client = Client::new(&db).await;

    let opened = client.get(&format!("/api/conversations/{id}")).await;
    let posted = client
        .post(
            &format!("/api/conversations/{id}/messages"),
            json!({ "text": "Hi" }),
        )
        .await;
    let marked = client
        .put(
            &format!("/api/conversations/{id}/read"),
            json!({ "message_id": id }),
        )
        .await;

    assert_eq!(opened.status, StatusCode::UNAUTHORIZED);
    assert_eq!(posted.status, StatusCode::UNAUTHORIZED);
    assert_eq!(marked.status, StatusCode::UNAUTHORIZED);
}
