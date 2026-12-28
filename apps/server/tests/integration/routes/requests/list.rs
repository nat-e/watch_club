use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club::domain::{
    contents::{ContentId, ContentType},
    requests,
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn lists_the_users_requests_ready_and_on_the_way(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let friend = support::create_user(&db, "grace").await;
    let ready_id = support::create_content(
        &db,
        ContentType::Movie,
        "1",
        "Adrift Again",
        Some("2003-10-08"),
    )
    .await;
    sqlx::query!(
        "UPDATE contents SET rating = 7.9, original_language = 'fr' WHERE id = $1",
        ready_id as ContentId,
    )
    .execute(&db)
    .await
    .unwrap();
    let on_the_way_id =
        support::create_content(&db, ContentType::Movie, "9000001", "Adélie", None).await;
    for content_id in [ready_id, on_the_way_id] {
        support::request_content(&db, user.id, content_id).await;
    }
    support::recommend_content(&db, &friend, ready_id, &[&user], None).await;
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
                    "release_date": "2003-10-08",
                    "rating": 7.9,
                    "original_language": "fr",
                    "recommenders": [{
                        "id": friend.id,
                        "username": "grace",
                        "profile_picture_id": null,
                    }],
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
