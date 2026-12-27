use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club::domain::contents::{ContentType, MediaType};
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

/// The ID of no Media File
const MISSING_ID: &str = "01a1f26b-170d-75e6-b05d-1b3ceacf37a0";

#[database_test]
async fn matches_the_media_file_to_the_media(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = support::admin_browser(&db).await;
    let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
    let media_file_id = support::create_media_file(&db, source_id, "Adélie.mkv").await;
    let adelie_id =
        support::create_content(&db, ContentType::Movie, "9000001", "Adélie", None).await;
    let adelie = support::media_ids(&db, adelie_id).await[0];

    let response = browser
        .put(
            &format!("/api/media-files/{media_file_id}/media"),
            json!({ "media_ids": [adelie] }),
        )
        .await;

    assert_eq!(response.status, StatusCode::NO_CONTENT, "{response:?}");
    assert_eq!(response.body, Value::Null);
    let listed = browser.get("/api/media-files").await;
    assert_eq!(listed.body["media_files"][0]["content"]["title"], "Adélie");
    assert_eq!(listed.body["unmatched_count"], 0);
}

#[database_test]
async fn answers_unprocessable_for_media_of_another_media_type(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = support::admin_browser(&db).await;
    let source_id = support::create_filesystem_source(&db, MediaType::TvShowEpisode).await;
    let media_file_id = support::create_media_file(&db, source_id, "Pilot.mkv").await;
    let adelie_id =
        support::create_content(&db, ContentType::Movie, "9000001", "Adélie", None).await;
    let adelie = support::media_ids(&db, adelie_id).await[0];

    let response = browser
        .put(
            &format!("/api/media-files/{media_file_id}/media"),
            json!({ "media_ids": [adelie] }),
        )
        .await;

    assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        response.body,
        json!({ "code": "unsuitable_media", "message": "a Media doesn't suit the Media File" })
    );
}

#[database_test]
async fn answers_not_found_for_a_media_file_that_doesnt_exist(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = support::admin_browser(&db).await;

    let response = browser
        .put(
            &format!("/api/media-files/{MISSING_ID}/media"),
            json!({ "media_ids": [] }),
        )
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
    let media_file_id = support::create_media_file(&db, source_id, "Adélie.mkv").await;
    let uri = format!("/api/media-files/{media_file_id}/media");
    let mut browser = Client::new(&db).await;

    let signed_out = browser.put(&uri, json!({ "media_ids": [] })).await;
    browser.sign_in(&user).await;
    let signed_in = browser.put(&uri, json!({ "media_ids": [] })).await;

    assert_eq!(signed_out.status, StatusCode::UNAUTHORIZED);
    assert_eq!(signed_in.status, StatusCode::FORBIDDEN);
}
