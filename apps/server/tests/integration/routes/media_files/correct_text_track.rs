use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club::domain::{contents::MediaType, library::media_files::MediaFileId};
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

/// The ID of no track
const MISSING_ID: &str = "01a1f26b-170d-75e6-b05d-1b3ceacf37a0";

/// Saves a video with a Text Track in English, and returns its ID.
async fn create_video(db: &watch_club::db::Pool) -> MediaFileId {
    let source_id = support::create_filesystem_source(db, MediaType::Movie).await;
    let media_file_id = support::create_media_file(db, source_id, "Sandglass.mkv").await;
    support::create_tracks(db, media_file_id, 1080, &[], &["en"]).await;
    media_file_id
}

/// Returns the Text Track as the Media Browser lists it.
async fn listed_track(browser: &mut Client) -> Value {
    let listed = browser.get("/api/media-files").await;
    listed.body["media_files"][0]["text_tracks"][0].clone()
}

/// Returns the URL that corrects the track.
fn correction_url(media_file_id: MediaFileId, track_id: &str) -> String {
    format!("/api/media-files/{media_file_id}/text-tracks/{track_id}/correction")
}

#[database_test]
async fn corrects_the_track(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = support::admin_browser(&db).await;
    let media_file_id = create_video(&db).await;
    let track = listed_track(&mut browser).await;
    let url = correction_url(media_file_id, track["id"].as_str().unwrap());

    let response = browser
        .put(
            &url,
            json!({ "language": "da", "is_forced": true, "is_sdh": true }),
        )
        .await;

    assert_eq!(response.status, StatusCode::NO_CONTENT, "{response:?}");
    assert_eq!(response.body, Value::Null);
    let corrected = listed_track(&mut browser).await;
    assert_eq!(corrected["id"], track["id"]);
    assert_eq!(corrected["language"], "da");
    assert_eq!(corrected["is_forced"], true);
    assert_eq!(corrected["is_sdh"], true);
    assert_eq!(
        corrected["detected"],
        json!({ "language": "en", "is_forced": false, "is_sdh": false })
    );
}

#[database_test]
async fn refuses_a_request_without_one_of_the_details_and_keeps_the_correction(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = support::admin_browser(&db).await;
    let media_file_id = create_video(&db).await;
    let track = listed_track(&mut browser).await;
    let url = correction_url(media_file_id, track["id"].as_str().unwrap());
    let correction = json!({ "language": "da", "is_forced": true, "is_sdh": true });
    browser.put(&url, correction.clone()).await;

    for field in ["language", "is_forced", "is_sdh"] {
        let mut body = correction.clone();
        body.as_object_mut().unwrap().remove(field);

        let response = browser.put(&url, body).await;

        assert_eq!(response.status, StatusCode::BAD_REQUEST, "{field}");
    }
    assert_eq!(listed_track(&mut browser).await["language"], "da");
}

#[database_test]
async fn answers_unprocessable_for_an_unknown_language(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = support::admin_browser(&db).await;
    let media_file_id = create_video(&db).await;
    let track = listed_track(&mut browser).await;
    let url = correction_url(media_file_id, track["id"].as_str().unwrap());

    let response = browser
        .put(
            &url,
            json!({ "language": "", "is_forced": true, "is_sdh": true }),
        )
        .await;

    assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        response.body,
        json!({ "code": "unknown_language", "message": "the language is unknown" })
    );
}

#[database_test]
async fn answers_not_found_for_a_track_that_doesnt_exist(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = support::admin_browser(&db).await;
    let url = correction_url(create_video(&db).await, MISSING_ID);

    let response = browser
        .put(
            &url,
            json!({ "language": "da", "is_forced": true, "is_sdh": true }),
        )
        .await;

    assert_eq!(response.status, StatusCode::NOT_FOUND);
    assert_eq!(
        response.body,
        json!({ "code": "not_found", "message": "no such track in the Media File" })
    );
}

#[database_test]
async fn refuses_users_other_than_the_instance_administrator(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let url = correction_url(create_video(&db).await, MISSING_ID);
    let mut browser = Client::new(&db).await;

    let signed_out = browser
        .put(
            &url,
            json!({ "language": "da", "is_forced": true, "is_sdh": true }),
        )
        .await;
    browser.sign_in(&user).await;
    let signed_in = browser
        .put(
            &url,
            json!({ "language": "da", "is_forced": true, "is_sdh": true }),
        )
        .await;

    assert_eq!(signed_out.status, StatusCode::UNAUTHORIZED);
    assert_eq!(signed_in.status, StatusCode::FORBIDDEN);
}
