//! Sharing a Playlist: `GET` and `PUT /api/playlists/{id}/access`, and the count of Shared Unseen
//! Playlists, which `PUT /api/playlists/seen` clears.

use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn shares_a_playlist_which_is_shared_unseen_until_the_user_leaves_their_playlists(
    db: PgPool,
) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let remy = support::create_user(&db, "remy").await;
    let mut ada_browser = Client::new(&db).await;
    ada_browser.sign_in(&ada).await;
    let mut remy_browser = Client::new(&db).await;
    remy_browser.sign_in(&remy).await;
    let created = ada_browser
        .post("/api/playlists", json!({ "name": "Weekend" }))
        .await;
    let id = created.body["id"].as_str().unwrap().to_owned();
    let access_path = format!("/api/playlists/{id}/access");

    let before = ada_browser.get(&access_path).await;
    let shared = ada_browser
        .put(
            &access_path,
            json!([{ "user_id": remy.id, "access": "view" }]),
        )
        .await;
    let after = ada_browser.get(&access_path).await;
    let unseen = remy_browser.get("/api/playlists/unseen-count").await;
    let remys = remy_browser.get("/api/playlists").await;
    let seen = remy_browser.put("/api/playlists/seen", json!(null)).await;
    let after_seen = remy_browser.get("/api/playlists/unseen-count").await;

    assert_eq!(before.status, StatusCode::OK, "{before:?}");
    assert_eq!(
        before.body,
        json!([{ "user": { "id": remy.id, "username": "remy", "profile_picture_id": null }, "access": null }])
    );
    assert_eq!(shared.status, StatusCode::NO_CONTENT, "{shared:?}");
    assert_eq!(after.body[0]["access"], "view");
    assert_eq!(unseen.status, StatusCode::OK, "{unseen:?}");
    assert_eq!(unseen.body, json!({ "count": 1 }));
    assert_eq!(remys.body["shared"][0]["id"], id);
    assert_eq!(remys.body["shared"][0]["is_shared_unseen"], true);
    assert_eq!(
        remys.body["shared"][0]["shared_with"],
        json!([{ "user": { "id": remy.id, "username": "remy", "profile_picture_id": null }, "access": "view" }])
    );
    assert_eq!(seen.status, StatusCode::NO_CONTENT, "{seen:?}");
    assert_eq!(after_seen.body, json!({ "count": 0 }));
}

#[database_test]
async fn only_the_owner_shares_with_users_who_exist(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let remy = support::create_user(&db, "remy").await;
    let mut ada_browser = Client::new(&db).await;
    ada_browser.sign_in(&ada).await;
    let mut remy_browser = Client::new(&db).await;
    remy_browser.sign_in(&remy).await;
    let created = ada_browser
        .post("/api/playlists", json!({ "name": "Weekend" }))
        .await;
    let id = created.body["id"].as_str().unwrap().to_owned();
    let access_path = format!("/api/playlists/{id}/access");
    ada_browser
        .put(
            &access_path,
            json!([{ "user_id": remy.id, "access": "edit" }]),
        )
        .await;
    let unknown_user = "01a25e9b-0000-7000-8000-000000000000";

    let listed_by_editor = remy_browser.get(&access_path).await;
    let shared_by_editor = remy_browser
        .put(
            &access_path,
            json!([{ "user_id": remy.id, "access": "view" }]),
        )
        .await;
    let shared_with_unknown = ada_browser
        .put(
            &access_path,
            json!([{ "user_id": unknown_user, "access": "view" }]),
        )
        .await;
    let unchanged = ada_browser.get(&access_path).await;

    assert_eq!(
        listed_by_editor.status,
        StatusCode::FORBIDDEN,
        "{listed_by_editor:?}"
    );
    assert_eq!(shared_by_editor.status, StatusCode::FORBIDDEN);
    assert_eq!(shared_by_editor.body["code"], "not_allowed");
    assert_eq!(
        shared_with_unknown.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{shared_with_unknown:?}"
    );
    assert_eq!(shared_with_unknown.body["code"], "unknown_user");
    assert_eq!(unchanged.body[0]["access"], "edit");
}
