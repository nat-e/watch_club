use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club::domain::contents::ContentType;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

/// The ID of no Problem Report
const MISSING_ID: &str = "01a1f26b-170d-75e6-b05d-1b3ceacf37a0";

#[database_test]
async fn archives_for_the_instance_administrator_only(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut administrator = support::admin_browser(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;
    let movie =
        support::create_content(&db, ContentType::Movie, "9000201", "Example Movie", None).await;
    let media_id = support::add_to_library(&db, movie).await;
    let body = json!({
        "media_file_id": support::media_file_of(&db, media_id).await,
        "category": "other",
        "device": "Example Browser",
    });
    browser.post("/api/problem-reports", body).await;
    let open = administrator.get("/api/problem-reports").await;
    let report_id = open.body[0]["id"].as_str().unwrap();
    let uri = format!("/api/problem-reports/{report_id}/archived");

    // Even their own
    let by_its_reporter = browser.put(&uri, json!(null)).await;
    let signed_out = Client::new(&db).await.put(&uri, json!(null)).await;
    let by_the_administrator = administrator.put(&uri, json!(null)).await;
    let again = administrator.put(&uri, json!(null)).await;

    assert_eq!(by_its_reporter.status, StatusCode::FORBIDDEN);
    assert_eq!(signed_out.status, StatusCode::UNAUTHORIZED);
    assert_eq!(by_the_administrator.status, StatusCode::NO_CONTENT);
    assert_eq!(by_the_administrator.body, Value::Null);
    assert_eq!(again.status, StatusCode::NO_CONTENT);
    let open = administrator.get("/api/problem-reports").await;
    assert_eq!(open.body, json!([]));
}

#[database_test]
async fn answers_not_found_for_a_report_that_doesnt_exist(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = support::admin_browser(&db).await;

    let response = browser
        .put(
            &format!("/api/problem-reports/{MISSING_ID}/archived"),
            json!(null),
        )
        .await;

    assert_eq!(response.status, StatusCode::NOT_FOUND);
    assert_eq!(
        response.body,
        json!({ "code": "not_found", "message": "no such Problem Report" })
    );
}
