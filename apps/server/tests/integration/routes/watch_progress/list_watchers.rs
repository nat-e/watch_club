use axum::http::StatusCode;
use jiff::Timestamp;
use serde_json::json;
use sqlx::PgPool;
use watch_club::domain::contents::ContentType;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn returns_only_who_watched_it_whether_they_finished_it_and_when(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let cinder_cove =
        support::create_content(&db, ContentType::TvShow, "9000002", "Cinder Cove", None).await;
    let episodes = support::add_released_season(&db, cinder_cove, 2).await;
    let mut graces_browser = Client::new(&db).await;
    graces_browser.sign_in(&grace).await;
    graces_browser
        .put(
            &format!("/api/contents/{cinder_cove}/watched"),
            json!({ "is_watched": true, "scope": { "kind": "media", "media_id": episodes[0] } }),
        )
        .await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    let response = browser
        .get(&format!("/api/contents/{cinder_cove}/watchers"))
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    let last_watched_at = &response.body[0]["last_watched_at"];
    let _: Timestamp = last_watched_at.as_str().unwrap().parse().unwrap();
    // Neither the Episode nor a position, which stay hers
    assert_eq!(
        response.body,
        json!([{
            "user": { "id": grace.id, "username": "grace", "profile_picture_id": null },
            "is_watched": false,
            "last_watched_at": last_watched_at,
        }])
    );
}

#[database_test]
async fn returns_none_for_an_unknown_content(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    let response = browser
        .get("/api/contents/01a1f51d-b4d0-7612-b428-7d695b6a08c4/watchers")
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(response.body, json!([]));
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);

    let response = Client::new(&db)
        .await
        .get("/api/contents/01a1f51d-b4d0-7612-b428-7d695b6a08c4/watchers")
        .await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}
