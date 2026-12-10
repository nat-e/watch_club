use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club::domain::contents::ContentType;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn requests_a_movie(db: PgPool) {
    let db = watch_club::db::instrument(db);
    support::create_instance_administrator(&db).await;
    let user = support::create_user(&db, "ada").await;
    let content_id = support::create_content(&db, ContentType::Movie, "194", "Amélie", None).await;
    let mut browser = Client::new(&db);
    browser.sign_in(&user).await;

    let response = browser
        .put(&format!("/api/me/requests/{content_id}"), json!(null))
        .await;

    assert_eq!(response.status, StatusCode::NO_CONTENT, "{response:?}");
    let my_requests = browser.get("/api/me/requests").await;
    assert_eq!(my_requests.body["on_the_way"].as_array().unwrap().len(), 1);
}

#[database_test]
async fn refuses_a_sports_event(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let content_id =
        support::create_content(&db, ContentType::SportsEvent, "ufc-309", "UFC 309", None).await;
    let mut browser = Client::new(&db);
    browser.sign_in(&user).await;

    let response = browser
        .put(&format!("/api/me/requests/{content_id}"), json!(null))
        .await;

    assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(response.body["code"], "not_requestable");
}

#[database_test]
async fn answers_not_found_for_an_unknown_content(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db);
    browser.sign_in(&user).await;

    let response = browser
        .put(
            "/api/me/requests/01a1f51d-b4d0-7612-b428-7d695b6a08c4",
            json!(null),
        )
        .await;

    assert_eq!(response.status, StatusCode::NOT_FOUND);
    assert_eq!(response.body["code"], "not_found");
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let response = Client::new(&db)
        .put(
            "/api/me/requests/01a1f51d-b4d0-7612-b428-7d695b6a08c4",
            json!(null),
        )
        .await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}
