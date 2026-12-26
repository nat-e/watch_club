use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

fn preferences() -> Value {
    json!({
        "locale": "fr-FR",
        "audio_language": "en",
        "subtitle_language": null,
        "languages_without_subtitles": ["en", "fr"],
        "prefers_sdh": true,
    })
}

#[database_test]
async fn saves_the_users_preferences(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser.put("/api/me/preferences", preferences()).await;

    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(response.body["preferences"], preferences());
    assert_eq!(
        browser.get("/api/me").await.body["preferences"],
        preferences()
    );
}

#[database_test]
async fn saves_polish_in_each_preference(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let polish = json!({
        "locale": "pl-PL",
        "audio_language": "pl",
        "subtitle_language": "pl",
        "languages_without_subtitles": ["pl"],
        "prefers_sdh": false,
    });

    let response = browser.put("/api/me/preferences", polish.clone()).await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(response.body["preferences"], polish);
    assert_eq!(browser.get("/api/me").await.body["preferences"], polish);
}

#[database_test]
async fn refuses_a_language_watchclub_does_not_have(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    for (field, language) in [
        ("locale", json!("de-DE")),
        ("audio_language", json!("de")),
        ("subtitle_language", json!("de")),
        ("languages_without_subtitles", json!(["de"])),
    ] {
        let mut body = preferences();
        body[field] = language;

        let response = browser.put("/api/me/preferences", body).await;

        assert_eq!(response.status, StatusCode::BAD_REQUEST, "{field}");
    }
}

#[database_test]
async fn refuses_preferences_without_one_that_has_no_default(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    for field in ["subtitle_language", "prefers_sdh"] {
        let mut body = preferences();
        body.as_object_mut().unwrap().remove(field);

        let response = browser.put("/api/me/preferences", body).await;

        assert_eq!(response.status, StatusCode::BAD_REQUEST, "{field}");
    }
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let response = Client::new(&db)
        .await
        .put("/api/me/preferences", preferences())
        .await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}
