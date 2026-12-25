//! A User's Playlists: `GET` and `POST /api/playlists`, renaming and deleting one.

use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn creates_lists_renames_and_deletes_a_playlist(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    let created = browser
        .post("/api/playlists", json!({ "name": " Weekend " }))
        .await;
    let id = created.body["id"].as_str().unwrap().to_owned();
    let listed = browser.get("/api/playlists").await;
    let renamed = browser
        .patch(&format!("/api/playlists/{id}"), json!({ "name": "Sunday" }))
        .await;
    let relisted = browser.get("/api/playlists").await;
    let deleted = browser.delete(&format!("/api/playlists/{id}")).await;
    let emptied = browser.get("/api/playlists").await;

    assert_eq!(created.status, StatusCode::CREATED, "{created:?}");
    assert_eq!(listed.status, StatusCode::OK, "{listed:?}");
    assert_eq!(
        listed.body,
        json!({
            "owned": [{
                "id": id,
                "name": "Weekend",
                "is_to_watch": false,
                "owner": { "id": ada.id, "username": "ada", "profile_picture_id": null },
                "shared_with": [],
                "poster": null,
                "content_counts": [],
                "is_shared_unseen": false,
            }],
            "shared": [],
        })
    );
    assert_eq!(renamed.status, StatusCode::NO_CONTENT, "{renamed:?}");
    assert_eq!(relisted.body["owned"][0]["name"], "Sunday");
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{deleted:?}");
    assert_eq!(emptied.body, json!({ "owned": [], "shared": [] }));
}

#[database_test]
async fn refuses_a_blank_or_long_name(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    let blank = browser
        .post("/api/playlists", json!({ "name": "  " }))
        .await;
    let long = browser
        .post("/api/playlists", json!({ "name": "a".repeat(31) }))
        .await;

    assert_eq!(blank.status, StatusCode::UNPROCESSABLE_ENTITY, "{blank:?}");
    assert_eq!(blank.body["code"], "name_empty");
    assert_eq!(long.status, StatusCode::UNPROCESSABLE_ENTITY, "{long:?}");
    assert_eq!(long.body["code"], "name_too_long");
    assert_eq!(long.body["max"], 30);
}

#[database_test]
async fn only_the_owner_renames_or_deletes_and_never_renames_to_watch(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let remy = support::create_user(&db, "remy").await;
    let eve = support::create_user(&db, "eve").await;
    let mut ada_browser = Client::new(&db).await;
    ada_browser.sign_in(&ada).await;
    let mut remy_browser = Client::new(&db).await;
    remy_browser.sign_in(&remy).await;
    let mut eve_browser = Client::new(&db).await;
    eve_browser.sign_in(&eve).await;
    let to_watch_id = sqlx::query_scalar!(
        r#"INSERT INTO playlists (owner_id, is_to_watch) VALUES ($1, true) RETURNING id AS "id: uuid::Uuid""#,
        ada.id as _,
    )
    .fetch_one(&db)
    .await
    .unwrap();
    ada_browser
        .put(
            &format!("/api/playlists/{to_watch_id}/access"),
            json!([{ "user_id": remy.id, "access": "edit" }]),
        )
        .await;
    let path = format!("/api/playlists/{to_watch_id}");

    let renamed_to_watch = ada_browser.patch(&path, json!({ "name": "Later" })).await;
    let renamed_by_editor = remy_browser.patch(&path, json!({ "name": "Mine" })).await;
    let deleted_by_editor = remy_browser.delete(&path).await;
    let renamed_by_stranger = eve_browser.patch(&path, json!({ "name": "Mine" })).await;
    let deleted_by_stranger = eve_browser.delete(&path).await;

    assert_eq!(
        renamed_to_watch.status,
        StatusCode::FORBIDDEN,
        "{renamed_to_watch:?}"
    );
    assert_eq!(renamed_to_watch.body["code"], "not_allowed");
    assert_eq!(renamed_by_editor.status, StatusCode::FORBIDDEN);
    assert_eq!(deleted_by_editor.status, StatusCode::FORBIDDEN);
    assert_eq!(deleted_by_editor.body["code"], "not_allowed");
    assert_eq!(renamed_by_stranger.status, StatusCode::NOT_FOUND);
    assert_eq!(renamed_by_stranger.body["code"], "not_found");
    assert_eq!(deleted_by_stranger.status, StatusCode::NOT_FOUND);
}
