use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn creates_a_link_that_signs_the_user_in(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    support::create_user(&db, "grace").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser.post_without_body("/api/me/app-sign-in-link").await;

    assert_eq!(response.status, StatusCode::CREATED, "{response:?}");
    let check = Client::new(&db)
        .await
        .post(
            "/api/app-sign-in/check",
            json!({ "token": response.body["token"] }),
        )
        .await;
    assert_eq!(check.body, json!({ "username": "ada" }));
}

#[database_test]
async fn replaces_the_users_last_link_but_nobody_elses(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let last = support::create_app_sign_in_link(&db, ada.id).await;
    let grace = support::create_user(&db, "grace").await;
    let of_grace = support::create_app_sign_in_link(&db, grace.id).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    browser.post_without_body("/api/me/app-sign-in-link").await;

    let replaced = browser
        .post("/api/app-sign-in", json!({ "token": last }))
        .await;
    assert_eq!(replaced.body["code"], "link_no_longer_works");
    let check = browser
        .post("/api/app-sign-in/check", json!({ "token": of_grace }))
        .await;
    assert_eq!(check.body["username"], "grace");
}

#[database_test]
async fn refuses_visitors_who_are_not_signed_in(db: PgPool) {
    let db = watch_club::db::instrument(db);

    let response = Client::new(&db)
        .await
        .post_without_body("/api/me/app-sign-in-link")
        .await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    assert_eq!(response.body["token"], Value::Null);
}
