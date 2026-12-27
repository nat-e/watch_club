use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club::domain::contents::ContentType;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn marks_each_scope_then_answers_the_same_when_nothing_changes(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let cinder_cove =
        support::create_content(&db, ContentType::TvShow, "9000002", "Cinder Cove", None).await;
    let episodes = support::add_released_season(&db, cinder_cove, 2).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    for scope in [
        json!({ "kind": "all" }),
        json!({ "kind": "group", "group_number": 1 }),
        json!({ "kind": "media", "media_id": episodes[1] }),
    ] {
        for is_watched in [true, true, false, false] {
            let response = browser
                .put(
                    &format!("/api/contents/{cinder_cove}/watched"),
                    json!({ "is_watched": is_watched, "scope": scope }),
                )
                .await;
            assert_eq!(response.status, StatusCode::NO_CONTENT, "{response:?}");
        }
    }
}

#[database_test]
async fn refuses_an_unknown_content_or_season(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let cinder_cove =
        support::create_content(&db, ContentType::TvShow, "9000002", "Cinder Cove", None).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    let unknown_content = browser
        .put(
            "/api/contents/01a1f51d-b4d0-7612-b428-7d695b6a08c4/watched",
            json!({ "is_watched": true, "scope": { "kind": "all" } }),
        )
        .await;
    let unknown_season = browser
        .put(
            &format!("/api/contents/{cinder_cove}/watched"),
            json!({ "is_watched": true, "scope": { "kind": "group", "group_number": 9 } }),
        )
        .await;

    for response in [unknown_content, unknown_season] {
        assert_eq!(response.status, StatusCode::NOT_FOUND, "{response:?}");
        assert_eq!(response.body["code"], "not_found");
    }
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);

    let response = Client::new(&db)
        .await
        .put(
            "/api/contents/01a1f51d-b4d0-7612-b428-7d695b6a08c4/watched",
            json!({ "is_watched": true, "scope": { "kind": "all" } }),
        )
        .await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}
