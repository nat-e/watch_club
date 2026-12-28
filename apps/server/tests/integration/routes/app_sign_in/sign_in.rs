use axum::http::{StatusCode, header::SET_COOKIE};
use serde_json::json;
use sqlx::PgPool;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn signs_the_app_in_and_keeps_the_users_other_sessions(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let token = support::create_app_sign_in_link(&db, user.id).await;
    let mut phone = Client::new(&db).await;

    let response = phone
        .post("/api/app-sign-in", json!({ "token": token }))
        .await;

    assert_eq!(response.status, StatusCode::CREATED, "{response:?}");
    assert!(response.headers.get(SET_COOKIE).is_none());
    phone.set_bearer_token(response.body["token"].as_str().unwrap());
    let me = phone.get("/api/me").await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.body, response.body["user"]);
    assert_eq!(me.body["username"], "ada");
    assert_eq!(browser.get("/api/me").await.status, StatusCode::OK);
}

#[database_test]
async fn refuses_a_used_expired_or_unknown_link(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let used = support::create_app_sign_in_link(&db, ada.id).await;
    let mut phone = Client::new(&db).await;
    phone
        .post("/api/app-sign-in", json!({ "token": used }))
        .await;
    let grace = support::create_user(&db, "grace").await;
    let expired = support::create_app_sign_in_link(&db, grace.id).await;
    support::expire_app_sign_in_link(&db, grace.id).await;
    let unknown = "A".repeat(43);

    for token in [used.as_str(), expired.as_str(), &unknown, "not-a-token"] {
        let response = phone
            .post("/api/app-sign-in", json!({ "token": token }))
            .await;

        assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY, "{token}");
        assert_eq!(response.body["code"], "link_no_longer_works", "{token}");
    }
}
