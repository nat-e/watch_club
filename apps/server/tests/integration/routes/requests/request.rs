use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club::{
    AppContext,
    domain::{
        contents::ContentType, requests::RequestableContents, sources::servarr::ServarrAppKind,
    },
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn requests_a_movie(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let content_id =
        support::create_content(&db, ContentType::Movie, "9000001", "Adélie", None).await;
    support::create_unreachable_app_source(&db, ServarrAppKind::Radarr).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser
        .put(&format!("/api/me/requests/{content_id}"), json!(null))
        .await;

    assert_eq!(response.status, StatusCode::NO_CONTENT, "{response:?}");
    let my_requests = browser.get("/api/me/requests").await;
    assert_eq!(my_requests.body["on_the_way"].as_array().unwrap().len(), 1);
}

#[database_test]
async fn refuses_a_content_in_the_library(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let content_id =
        support::create_content(&db, ContentType::SportsEvent, "ev-9000002", "ICF 109", None).await;
    support::add_to_library(&db, content_id).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser
        .put(&format!("/api/me/requests/{content_id}"), json!(null))
        .await;

    assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(response.body["code"], "not_requestable");
}

#[database_test]
async fn refuses_a_content_no_source_can_download(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let content_id =
        support::create_content(&db, ContentType::Book, "28722", "Frankenstein", None).await;
    support::create_unreachable_app_source(&db, ServarrAppKind::Radarr).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser
        .put(&format!("/api/me/requests/{content_id}"), json!(null))
        .await;

    assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(response.body["code"], "not_requestable");
    let my_requests = browser.get("/api/me/requests").await;
    assert_eq!(my_requests.body, json!({ "ready": [], "on_the_way": [] }));
}

#[database_test]
async fn only_takes_open_content_unless_the_host_allows_all(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let protected_id =
        support::create_content(&db, ContentType::Movie, "9000001", "Adélie", None).await;
    let open_id =
        support::create_content(&db, ContentType::Movie, "643", "Battleship Potemkin", None).await;
    support::create_unreachable_app_source(&db, ServarrAppKind::Radarr).await;
    let mut browser = Client::with_context(AppContext {
        requestable_contents: RequestableContents::OpenContentsOnly,
        ..support::app_context(&db).await
    });
    browser.sign_in(&user).await;

    let play_state = browser
        .get(&format!(
            "/api/contents/play-state?content_ids={protected_id}"
        ))
        .await;
    let protected = browser
        .put(&format!("/api/me/requests/{protected_id}"), json!(null))
        .await;
    let open = browser
        .put(&format!("/api/me/requests/{open_id}"), json!(null))
        .await;

    assert_eq!(
        play_state.body[protected_id.to_string()]["availability"],
        json!({ "kind": "not_requestable", "reason": "not_open_content" })
    );
    assert_eq!(protected.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(protected.body["code"], "not_requestable");
    assert_eq!(open.status, StatusCode::NO_CONTENT, "{open:?}");
}

#[database_test]
async fn answers_not_found_for_an_unknown_content(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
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
        .await
        .put(
            "/api/me/requests/01a1f51d-b4d0-7612-b428-7d695b6a08c4",
            json!(null),
        )
        .await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}
