use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club::domain::{contents::ContentType, requests};
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn lists_the_users_requests_ready_and_on_the_way(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let ready_id =
        support::create_content(&db, ContentType::Movie, "1", "Adrift Again", None).await;
    let on_the_way_id =
        support::create_content(&db, ContentType::Movie, "9000001", "Adélie", None).await;
    for content_id in [ready_id, on_the_way_id] {
        requests::request_content(&support::app_context(&db).await, user.id, content_id)
            .await
            .unwrap();
    }
    support::add_to_library(&db, ready_id).await;
    support::finish_download(&db, ready_id).await;
    requests::sync_content_requests_with_sources(&support::app_context(&db).await)
        .await
        .unwrap();
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser.get("/api/me/requests").await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(
        response.body,
        json!({
            "ready": [{
                "content": {
                    "id": ready_id,
                    "content_type": "movie",
                    "external_id": "1",
                    "title": "Adrift Again",
                    "poster": null,
                },
                "is_unseen": true,
            }],
            "on_the_way": [{
                "content": {
                    "id": on_the_way_id,
                    "content_type": "movie",
                    "external_id": "9000001",
                    "title": "Adélie",
                    "poster": null,
                },
                "status": { "kind": "searching" },
                "is_unseen": true,
                "episodes": null,
            }],
        })
    );
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let response = Client::new(&db).await.get("/api/me/requests").await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}
