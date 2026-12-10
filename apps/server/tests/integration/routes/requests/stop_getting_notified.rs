use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club::domain::{contents::ContentType, requests};
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn takes_the_request_out_of_the_users_requests(db: PgPool) {
    let db = watch_club::db::instrument(db);
    support::create_instance_administrator(&db).await;
    let user = support::create_user(&db, "ada").await;
    let content_id = support::create_content(&db, ContentType::Movie, "194", "Amélie", None).await;
    requests::request_content(&db, user.id, content_id)
        .await
        .unwrap();
    let mut browser = Client::new(&db);
    browser.sign_in(&user).await;

    let response = browser
        .delete(&format!("/api/me/requests/{content_id}"))
        .await;

    assert_eq!(response.status, StatusCode::NO_CONTENT, "{response:?}");
    let my_requests = browser.get("/api/me/requests").await;
    assert_eq!(my_requests.body["ready"], json!([]));
    assert_eq!(my_requests.body["on_the_way"], json!([]));
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let response = Client::new(&db)
        .delete("/api/me/requests/01a1f51d-b4d0-7612-b428-7d695b6a08c4")
        .await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}
