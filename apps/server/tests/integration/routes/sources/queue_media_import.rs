use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

/// A folder that exists wherever the tests run
const FOLDER: &str = env!("CARGO_MANIFEST_DIR");

/// The ID of no Source
const MISSING_ID: &str = "01a1f26b-170d-75e6-b05d-1b3ceacf37a0";

/// Creates a Filesystem Source of Movies, which imports, and returns the URI of its imports.
async fn create_movies_folder(browser: &mut Client) -> String {
    create_folder(browser, "movie").await
}

/// Creates a Filesystem Source of this Media Type, and returns the URI of its imports.
async fn create_folder(browser: &mut Client, media_type: &str) -> String {
    let response = browser
        .post(
            "/api/sources",
            json!({ "type": "filesystem", "media_type": media_type, "path": FOLDER }),
        )
        .await;
    assert_eq!(response.status, StatusCode::CREATED, "{response:?}");
    format!(
        "/api/sources/{}/media-imports",
        response.body["id"].as_str().unwrap()
    )
}

#[database_test]
async fn queues_an_import_of_the_sources_new_and_changed_files(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = support::admin_browser(&db).await;
    let uri = create_movies_folder(&mut browser).await;

    let response = browser
        .post(&uri, json!({ "scope": "new_and_changed" }))
        .await;

    assert_eq!(response.status, StatusCode::ACCEPTED, "{response:?}");
    assert_eq!(response.body, Value::Null);
    assert_eq!(
        browser.get("/api/sources").await.body[0]["import_status"]["is_importing"],
        json!(true)
    );
}

#[database_test]
async fn queues_an_import_of_all_the_sources_files(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = support::admin_browser(&db).await;
    let uri = create_movies_folder(&mut browser).await;

    let response = browser.post(&uri, json!({ "scope": "all" })).await;

    assert_eq!(response.status, StatusCode::ACCEPTED, "{response:?}");
}

#[database_test]
async fn answers_a_conflict_while_an_import_waits_or_runs(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = support::admin_browser(&db).await;
    let uri = create_movies_folder(&mut browser).await;
    browser.post(&uri, json!({ "scope": "all" })).await;

    let response = browser.post(&uri, json!({ "scope": "all" })).await;

    assert_eq!(response.status, StatusCode::CONFLICT, "{response:?}");
    assert_eq!(
        response.body,
        json!({
            "code": "already_importing",
            "message": "an import for the Source waits or runs",
        })
    );
}

#[database_test]
async fn answers_not_found_for_a_source_that_cant_import_yet(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = support::admin_browser(&db).await;
    let sports_events = create_folder(&mut browser, "sports_event").await;

    let response = browser
        .post(&sports_events, json!({ "scope": "new_and_changed" }))
        .await;

    assert_eq!(response.status, StatusCode::NOT_FOUND, "{response:?}");
    assert_eq!(
        response.body,
        json!({
            "code": "not_found",
            "message": "no Source that imports has this ID",
        })
    );
}

#[database_test]
async fn answers_not_found_for_a_source_that_doesnt_exist(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = support::admin_browser(&db).await;

    let response = browser
        .post(
            &format!("/api/sources/{MISSING_ID}/media-imports"),
            json!({ "scope": "new_and_changed" }),
        )
        .await;

    assert_eq!(response.status, StatusCode::NOT_FOUND, "{response:?}");
}

#[database_test]
async fn refuses_users_other_than_the_instance_administrator(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut admin = support::admin_browser(&db).await;
    let uri = create_movies_folder(&mut admin).await;
    let user = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db);

    let signed_out = browser.post(&uri, json!({ "scope": "all" })).await;
    browser.sign_in(&user).await;
    let signed_in = browser.post(&uri, json!({ "scope": "all" })).await;

    assert_eq!(signed_out.status, StatusCode::UNAUTHORIZED);
    assert_eq!(signed_in.status, StatusCode::FORBIDDEN);
    assert_eq!(
        admin.get("/api/sources").await.body[0]["import_status"]["is_importing"],
        json!(false)
    );
}
