//! `GET /api/conversations/recipients`, the Users a User can recommend Content to.

use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn lists_every_other_user_by_username_without_their_role(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let remy = support::create_user(&db, "remy").await;
    let admin = support::create_instance_administrator(&db).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&remy).await;

    let response = browser.get("/api/conversations/recipients").await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(
        response.body,
        json!([{ "id": admin.id, "username": "admin", "profile_picture_id": null }])
    );
}
