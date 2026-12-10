use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club::domain::{contents::ContentType, requests};
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn lists_the_users_requests_ready_and_on_the_way(db: PgPool) {
    let db = watch_club::db::instrument(db);
    support::create_instance_administrator(&db).await;
    let user = support::create_user(&db, "ada").await;
    let ready_id = support::create_content(&db, ContentType::Movie, "1", "Alien", None).await;
    let on_the_way_id =
        support::create_content(&db, ContentType::Movie, "194", "Amélie", None).await;
    for content_id in [ready_id, on_the_way_id] {
        requests::request_content(&db, user.id, content_id)
            .await
            .unwrap();
    }
    support::add_to_library(&db, ready_id).await;
    support::finish_download(&db, ready_id).await;
    requests::refresh(
        &db,
        &support::unreachable_metadata_providers(),
        &support::encryption_key(),
        &support::http_client(),
    )
    .await
    .unwrap();
    let mut browser = Client::new(&db);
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
                    "title": "Alien",
                    "poster": null,
                },
                "is_unseen": true,
            }],
            "on_the_way": [{
                "content": {
                    "id": on_the_way_id,
                    "content_type": "movie",
                    "external_id": "194",
                    "title": "Amélie",
                    "poster": null,
                },
                "status": { "kind": "searching" },
                "is_unseen": true,
                "episodes": null,
            }],
            "instance_administrator": "admin",
        })
    );
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let response = Client::new(&db).get("/api/me/requests").await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}
