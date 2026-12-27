use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club::{
    db::Pool,
    domain::{
        contents::{ContentType, MediaType},
        library::media_files::MediaFileId,
    },
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

/// The ID of no Media File
const MISSING_ID: &str = "01a1f26b-170d-75e6-b05d-1b3ceacf37a0";

/// Saves a Movie in the Library, and returns its video.
async fn create_movie(db: &Pool) -> MediaFileId {
    let movie =
        support::create_content(db, ContentType::Movie, "9000201", "Example Movie", None).await;
    let media_id = support::add_to_library(db, movie).await;
    support::media_file_of(db, media_id).await
}

/// Returns the open Problem Reports, as the Instance Administrator reads them.
async fn open_reports(db: &Pool) -> Vec<Value> {
    let mut administrator = support::admin_browser(db).await;
    let listed = administrator.get("/api/problem-reports").await;
    listed.body.as_array().unwrap().clone()
}

#[database_test]
async fn reports_as_the_signed_in_user_with_every_field(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let remy = support::create_user(&db, "remy").await;
    let media_file_id = create_movie(&db).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    let response = browser
        .post(
            "/api/problem-reports",
            json!({
                "media_file_id": media_file_id,
                "category": "wrong_video",
                "comment": " It's another movie ",
                "position_seconds": 61.5,
                "audio": "English",
                "subtitles": "Off",
                "quality": "Auto (1080p)",
                "device": "Example Browser",
                // Changes nothing: the reporter is the signed-in User
                "reporter_id": remy.id,
            }),
        )
        .await;

    assert_eq!(response.status, StatusCode::NO_CONTENT, "{response:?}");
    let reports = open_reports(&db).await;
    assert_eq!(reports.len(), 1);
    let report = &reports[0];
    assert_eq!(report["reported_by"]["username"], "ada");
    assert_eq!(report["category"], "wrong_video");
    assert_eq!(report["comment"], "It's another movie");
    assert_eq!(report["position_seconds"], 61.5);
    assert_eq!(report["audio"], "English");
    assert_eq!(report["subtitles"], "Off");
    assert_eq!(report["quality"], "Auto (1080p)");
    assert_eq!(report["device"], "Example Browser");
}

#[database_test]
async fn reports_with_only_the_required_fields(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let media_file_id = create_movie(&db).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    let left_out = json!({
        "media_file_id": media_file_id,
        "category": "player",
        "device": "Example Browser",
    });
    let nulls = json!({
        "media_file_id": media_file_id,
        "category": "player",
        "comment": null,
        "position_seconds": null,
        "audio": null,
        "subtitles": null,
        "quality": null,
        "device": "Example Browser",
    });
    for body in [left_out, nulls] {
        let response = browser.post("/api/problem-reports", body).await;
        assert_eq!(response.status, StatusCode::NO_CONTENT, "{response:?}");
    }

    let reports = open_reports(&db).await;
    assert_eq!(reports.len(), 2);
    for report in &reports {
        for field in [
            "comment",
            "position_seconds",
            "audio",
            "subtitles",
            "quality",
        ] {
            assert_eq!(report[field], Value::Null, "{field}");
        }
    }
}

#[database_test]
async fn answers_unprocessable_for_details_that_are_too_long(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let media_file_id = create_movie(&db).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    let response = browser
        .post(
            "/api/problem-reports",
            json!({
                "media_file_id": media_file_id,
                "category": "other",
                "comment": "a".repeat(1_001),
                "device": "Example Browser",
            }),
        )
        .await;

    assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(response.body["code"], "comment_too_long");
    assert_eq!(response.body["max"], 1_000);
}

#[database_test]
async fn answers_bad_request_for_an_impossible_position_or_a_blank_device(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let media_file_id = create_movie(&db).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    // JSON has no NaN nor infinity: a number too large to count stands for them
    for (position_seconds, device) in [
        (json!(-1), "Example Browser"),
        (json!(1e300), "Example Browser"),
        (json!("NaN"), "Example Browser"),
        (json!(1), " "),
    ] {
        let response = browser
            .post(
                "/api/problem-reports",
                json!({
                    "media_file_id": media_file_id,
                    "category": "other",
                    "position_seconds": position_seconds,
                    "device": device,
                }),
            )
            .await;
        assert_eq!(response.status, StatusCode::BAD_REQUEST, "{response:?}");
        assert_eq!(response.body["code"], "invalid_request");
    }
    assert_eq!(open_reports(&db).await, Vec::<Value>::new());
}

#[database_test]
async fn answers_not_found_for_a_missing_media_file_or_an_ebook(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let source_id = support::create_filesystem_source(&db, MediaType::Ebook).await;
    let ebook = support::create_ebook_file(&db, source_id, "Example Book.epub").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    for media_file_id in [MISSING_ID.to_owned(), ebook.to_string()] {
        let response = browser
            .post(
                "/api/problem-reports",
                json!({
                    "media_file_id": media_file_id,
                    "category": "other",
                    "device": "Example Browser",
                }),
            )
            .await;
        assert_eq!(response.status, StatusCode::NOT_FOUND);
        assert_eq!(
            response.body,
            json!({ "code": "not_found", "message": "no such video in the Library" })
        );
    }
}

#[database_test]
async fn refuses_signed_out_visitors(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let media_file_id = create_movie(&db).await;
    let mut browser = Client::new(&db).await;

    let response = browser
        .post(
            "/api/problem-reports",
            json!({
                "media_file_id": media_file_id,
                "category": "other",
                "device": "Example Browser",
            }),
        )
        .await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}
