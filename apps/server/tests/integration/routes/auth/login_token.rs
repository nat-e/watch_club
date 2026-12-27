use axum::http::{StatusCode, header::SET_COOKIE};
use serde_json::json;
use sqlx::PgPool;
use watch_club_test_macros::database_test;

use crate::support::{self, Client, PASSWORD};

#[database_test]
async fn gives_the_app_a_token_that_signs_its_requests_in(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let mut app = Client::new(&db).await;

    app.sign_in_app(&user).await;

    let me = app.get("/api/me").await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.body["username"], "ada");
}

#[database_test]
async fn sets_no_cookie(db: PgPool) {
    let db = watch_club::db::instrument(db);
    support::create_user(&db, "ada").await;

    let credentials = json!({ "username": "ada", "password": PASSWORD });
    let response = Client::new(&db)
        .await
        .post("/api/auth/login/token", credentials)
        .await;

    assert_eq!(response.status, StatusCode::CREATED);
    assert!(!response.headers.contains_key(SET_COOKIE));
}

#[database_test]
async fn refuses_wrong_credentials(db: PgPool) {
    let db = watch_club::db::instrument(db);
    support::create_user(&db, "ada").await;

    let credentials = json!({ "username": "ada", "password": "wrong password" });
    let response = Client::new(&db)
        .await
        .post("/api/auth/login/token", credentials)
        .await;

    assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(response.body["code"], "wrong_credentials");
}
