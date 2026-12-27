use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club::domain::contents::ContentType;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn returns_the_progress_of_the_media_the_user_started(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let cinder_cove =
        support::create_content(&db, ContentType::TvShow, "9000002", "Cinder Cove", None).await;
    let episodes = support::add_released_season(&db, cinder_cove, 2).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;
    browser
        .put(
            &format!("/api/contents/{cinder_cove}/watched"),
            json!({ "is_watched": true, "scope": { "kind": "media", "media_id": episodes[0] } }),
        )
        .await;

    let response = browser
        .get(&format!("/api/contents/{cinder_cove}/watch-progress"))
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(
        response.body,
        json!({ episodes[0].to_string(): { "is_watched": true, "percent": null } })
    );
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);

    let response = Client::new(&db)
        .await
        .get("/api/contents/01a1f51d-b4d0-7612-b428-7d695b6a08c4/watch-progress")
        .await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}
