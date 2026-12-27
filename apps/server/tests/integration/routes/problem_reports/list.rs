use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club::domain::contents::ContentType;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn lists_the_open_ones_unless_asked_for_the_archived_ones(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = support::admin_browser(&db).await;
    let movie =
        support::create_content(&db, ContentType::Movie, "9000201", "Example Movie", None).await;
    let media_id = support::add_to_library(&db, movie).await;
    let media_file_id = support::media_file_of(&db, media_id).await;
    for category in ["audio", "slow"] {
        let body = json!({
            "media_file_id": media_file_id,
            "category": category,
            "device": "Example Browser",
        });
        browser.post("/api/problem-reports", body).await;
    }
    let open = browser.get("/api/problem-reports").await;
    assert_eq!(open.status, StatusCode::OK, "{open:?}");
    assert_eq!(open.body[0]["category"], "slow");
    assert_eq!(open.body[0]["archived_at"], json!(null));
    assert_eq!(open.body[0]["file_name"], "movie.mkv");
    assert_eq!(open.body[0]["titles"]["content"]["title"], "Example Movie");

    let slow_id = open.body[0]["id"].as_str().unwrap();
    browser
        .put(
            &format!("/api/problem-reports/{slow_id}/archived"),
            json!(null),
        )
        .await;

    let open = browser.get("/api/problem-reports?archived=false").await;
    let archived = browser.get("/api/problem-reports?archived=true").await;
    assert_eq!(open.body.as_array().unwrap().len(), 1);
    assert_eq!(open.body[0]["category"], "audio");
    assert_eq!(archived.body.as_array().unwrap().len(), 1);
    assert_eq!(archived.body[0]["id"], slow_id);
    assert!(archived.body[0]["archived_at"].is_string());
}

#[database_test]
async fn refuses_users_other_than_the_instance_administrator(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;

    let signed_out = browser.get("/api/problem-reports").await;
    browser.sign_in(&user).await;
    let signed_in = browser.get("/api/problem-reports").await;

    assert_eq!(signed_out.status, StatusCode::UNAUTHORIZED);
    assert_eq!(signed_in.status, StatusCode::FORBIDDEN);
}
