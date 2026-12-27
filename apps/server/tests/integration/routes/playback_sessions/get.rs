use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club::domain::contents::ContentType;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn returns_the_connected_screen_of_the_user(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let movie = support::create_content(&db, ContentType::Movie, "9000001", "Adélie", None).await;
    let media_id = support::add_to_library(&db, movie).await;
    let media_file_id = support::media_file_of(&db, media_id).await;
    let context = support::app_context(&db).await;
    let mut adas_browser = Client::with_context(context.clone());
    adas_browser.sign_in(&ada).await;
    let mut graces_browser = Client::with_context(context.clone());
    graces_browser.sign_in(&grace).await;

    support::play(&mut adas_browser, support::PHONE, media_file_id).await;
    let while_disconnected = adas_browser.get("/api/me/playback-session").await;
    let _screen = support::watch(&context, &ada, media_file_id).await;
    let for_ada = adas_browser.get("/api/me/playback-session").await;
    let for_grace = graces_browser.get("/api/me/playback-session").await;

    assert_eq!(for_ada.status, StatusCode::OK, "{for_ada:?}");
    assert_eq!(while_disconnected.body, Value::Null);
    assert_eq!(
        for_ada.body["screen"],
        json!({ "id": support::LAPTOP, "kind": "browser", "name": "Chrome on Mac" })
    );
    assert_eq!(for_ada.body["playing"]["content"]["title"], "Adélie");
    assert_eq!(for_grace.status, StatusCode::OK, "{for_grace:?}");
    assert_eq!(for_grace.body, Value::Null);
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);

    let response = Client::new(&db).await.get("/api/me/playback-session").await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{response:?}");
}
