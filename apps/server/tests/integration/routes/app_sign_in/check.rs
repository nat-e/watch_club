use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn says_who_the_link_signs_in_without_using_it(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let token = support::create_app_sign_in_link(&db, user.id).await;
    let mut phone = Client::new(&db).await;

    for _ in 0..2 {
        let response = phone
            .post("/api/app-sign-in/check", json!({ "token": token }))
            .await;

        assert_eq!(response.status, StatusCode::OK);
        assert_eq!(response.body, json!({ "username": "ada" }));
    }

    let signed_in = phone
        .post("/api/app-sign-in", json!({ "token": token }))
        .await;
    assert_eq!(signed_in.status, StatusCode::CREATED, "{signed_in:?}");
}

#[database_test]
async fn says_nobody_once_the_link_no_longer_works(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let expired = support::create_app_sign_in_link(&db, ada.id).await;
    support::expire_app_sign_in_link(&db, ada.id).await;
    let grace = support::create_user(&db, "grace").await;
    let used = support::create_app_sign_in_link(&db, grace.id).await;
    let mut phone = Client::new(&db).await;
    phone
        .post("/api/app-sign-in", json!({ "token": used }))
        .await;
    let unknown = "A".repeat(43);

    for token in [expired.as_str(), used.as_str(), &unknown, "not-a-token"] {
        let response = phone
            .post("/api/app-sign-in/check", json!({ "token": token }))
            .await;

        assert_eq!(response.status, StatusCode::OK, "{token}");
        assert_eq!(response.body, json!({ "username": null }), "{token}");
    }
}
