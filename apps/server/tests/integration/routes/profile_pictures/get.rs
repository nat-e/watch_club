use axum::http::{
    StatusCode,
    header::{CACHE_CONTROL, CONTENT_TYPE},
};
use sqlx::PgPool;
use watch_club::domain::accounts::profile_pictures;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn returns_a_picture_to_another_user_who_keeps_it(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let remy = support::create_user(&db, "remy").await;
    let picture_id = support::give_profile_picture(&context, ada.id).await;
    let jpeg = profile_pictures::read(&context.profile_picture_files, picture_id)
        .await
        .unwrap();
    let mut app = Client::with_context(context);
    app.sign_in_app(&remy).await;

    let response = app
        .get(&format!("/api/profile-pictures/{picture_id}"))
        .await;

    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(response.headers[CONTENT_TYPE], "image/jpeg");
    assert_eq!(
        response.headers[CACHE_CONTROL],
        "private, max-age=31536000, immutable"
    );
    assert_eq!(Some(response.bytes), jpeg);
}

#[database_test]
async fn says_when_there_is_no_such_picture(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let unknown = browser
        .get("/api/profile-pictures/5a0de4c1-6d0f-4c4e-9b1c-6d1f0e6f2a3b")
        .await;
    let not_an_id = browser.get("/api/profile-pictures/ada.jpg").await;

    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
    assert_eq!(unknown.body["code"], "not_found");
    assert_eq!(not_an_id.status, StatusCode::BAD_REQUEST);
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let user = support::create_user(&db, "ada").await;
    let picture_id = support::give_profile_picture(&context, user.id).await;

    let response = Client::with_context(context)
        .get(&format!("/api/profile-pictures/{picture_id}"))
        .await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}
