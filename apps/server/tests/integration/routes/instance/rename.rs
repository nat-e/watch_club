use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn changes_the_name_that_signed_out_visitors_see(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut admin_browser = support::admin_browser(&db).await;

    let renamed = admin_browser
        .patch("/api/instance", json!({ "name": "  Movie Night " }))
        .await;

    assert_eq!(renamed.status, StatusCode::NO_CONTENT, "{renamed:?}");
    assert_eq!(name_for_visitors(&db).await, "Movie Night");
}

#[database_test]
async fn accepts_a_name_of_30_accented_characters(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut admin_browser = support::admin_browser(&db).await;
    let name = "é".repeat(30);

    let renamed = admin_browser
        .patch("/api/instance", json!({ "name": name }))
        .await;

    assert_eq!(renamed.status, StatusCode::NO_CONTENT, "{renamed:?}");
    assert_eq!(name_for_visitors(&db).await, name);
}

#[database_test]
async fn refuses_a_blank_or_long_name(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut admin_browser = support::admin_browser(&db).await;

    let blank = admin_browser
        .patch("/api/instance", json!({ "name": "  " }))
        .await;
    let long = admin_browser
        .patch("/api/instance", json!({ "name": "é".repeat(31) }))
        .await;

    assert_eq!(blank.status, StatusCode::UNPROCESSABLE_ENTITY, "{blank:?}");
    assert_eq!(blank.body["code"], "name_empty");
    assert_eq!(long.status, StatusCode::UNPROCESSABLE_ENTITY, "{long:?}");
    assert_eq!(long.body["code"], "name_too_long");
    assert_eq!(long.body["max"], 30);
    assert_eq!(name_for_visitors(&db).await, "WatchClub");
}

#[database_test]
async fn only_the_instance_administrator_renames(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let mut ada_browser = Client::new(&db).await;
    ada_browser.sign_in(&ada).await;
    let new_name = json!({ "name": "Movie Night" });

    let signed_out = Client::new(&db)
        .await
        .patch("/api/instance", new_name.clone())
        .await;
    let other_user = ada_browser.patch("/api/instance", new_name).await;

    assert_eq!(
        signed_out.status,
        StatusCode::UNAUTHORIZED,
        "{signed_out:?}"
    );
    assert_eq!(other_user.status, StatusCode::FORBIDDEN, "{other_user:?}");
    assert_eq!(name_for_visitors(&db).await, "WatchClub");
}

/// Returns the Instance Name the API gives to someone who isn't signed in.
async fn name_for_visitors(db: &watch_club::db::Pool) -> String {
    let instance = Client::new(db).await.get("/api/instance").await;
    instance.body["name"].as_str().unwrap().to_owned()
}
