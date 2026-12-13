use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club::domain::contents::MediaType;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

/// The ID of no Media File
const MISSING_ID: &str = "01a1f26b-170d-75e6-b05d-1b3ceacf37a0";

#[database_test]
async fn removes_the_media_file(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = support::admin_browser(&db).await;
    let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
    let media_file_id = support::create_media_file(&db, source_id, "Amélie.mkv").await;

    let response = browser
        .delete(&format!("/api/media-files/{media_file_id}"))
        .await;

    assert_eq!(response.status, StatusCode::NO_CONTENT, "{response:?}");
    assert_eq!(response.body, Value::Null);
    assert_eq!(browser.get("/api/media-files").await.body["total_count"], 0);
}

#[database_test]
async fn answers_not_found_for_a_media_file_that_doesnt_exist(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = support::admin_browser(&db).await;

    let response = browser
        .delete(&format!("/api/media-files/{MISSING_ID}"))
        .await;

    assert_eq!(response.status, StatusCode::NOT_FOUND);
    assert_eq!(
        response.body,
        json!({ "code": "not_found", "message": "no such Media File" })
    );
}

#[database_test]
async fn refuses_users_other_than_the_instance_administrator(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
    let media_file_id = support::create_media_file(&db, source_id, "Amélie.mkv").await;
    let uri = format!("/api/media-files/{media_file_id}");
    let mut browser = Client::new(&db).await;

    let signed_out = browser.delete(&uri).await;
    browser.sign_in(&user).await;
    let signed_in = browser.delete(&uri).await;

    assert_eq!(signed_out.status, StatusCode::UNAUTHORIZED);
    assert_eq!(signed_in.status, StatusCode::FORBIDDEN);
    let mut admin = support::admin_browser(&db).await;
    assert_eq!(admin.get("/api/media-files").await.body["total_count"], 1);
}
