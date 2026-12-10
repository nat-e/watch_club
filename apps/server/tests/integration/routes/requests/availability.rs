use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club::domain::contents::ContentType;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn offers_to_request_a_movie_then_shows_the_status_of_its_request(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let content_id =
        support::create_content(&db, ContentType::Movie, "194", "Amélie", Some("2001-04-25")).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let uri = format!("/api/contents/{content_id}/availability");

    let before = browser.get(&uri).await;
    browser
        .put(&format!("/api/me/requests/{content_id}"), json!(null))
        .await;
    let after = browser.get(&uri).await;

    assert_eq!(before.status, StatusCode::OK, "{before:?}");
    assert_eq!(before.body, json!({ "kind": "requestable" }));
    assert_eq!(
        after.body,
        json!({ "kind": "requested", "status": { "kind": "searching" } })
    );
}

#[database_test]
async fn shows_a_movie_in_the_library(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let content_id = support::create_content(&db, ContentType::Movie, "194", "Amélie", None).await;
    support::add_to_library(&db, content_id).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser
        .get(&format!("/api/contents/{content_id}/availability"))
        .await;

    assert_eq!(response.body, json!({ "kind": "in_library" }));
}

#[database_test]
async fn answers_not_found_for_an_unknown_content(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser
        .get("/api/contents/01a1f51d-b4d0-7612-b428-7d695b6a08c4/availability")
        .await;

    assert_eq!(response.status, StatusCode::NOT_FOUND);
    assert_eq!(response.body["code"], "not_found");
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let response = Client::new(&db)
        .await
        .get("/api/contents/01a1f51d-b4d0-7612-b428-7d695b6a08c4/availability")
        .await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}
