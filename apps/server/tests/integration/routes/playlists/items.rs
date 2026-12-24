//! A Playlist's Contents: listing a page, adding and removing one, the search results it holds,
//! and the Playlists that hold a Content.

use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club::domain::contents::ContentType;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn adds_lists_and_removes_contents(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let adelie = support::create_content(
        &db,
        ContentType::Movie,
        "9000001",
        "Adélie",
        Some("2003-10-08"),
    )
    .await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;
    let created = browser
        .post("/api/playlists", json!({ "name": "Weekend" }))
        .await;
    let id = created.body["id"].as_str().unwrap().to_owned();
    let item_path = format!("/api/playlists/{id}/items/{adelie}");

    let added = browser.put(&item_path, json!(null)).await;
    let added_again = browser.put(&item_path, json!(null)).await;
    let listed = browser.get(&format!("/api/playlists/{id}/items")).await;
    let holding = browser
        .get(&format!("/api/contents/{adelie}/playlists"))
        .await;
    let removed = browser.delete(&item_path).await;
    let emptied = browser.get(&format!("/api/playlists/{id}/items")).await;

    assert_eq!(added.status, StatusCode::NO_CONTENT, "{added:?}");
    assert_eq!(
        added_again.status,
        StatusCode::NO_CONTENT,
        "{added_again:?}"
    );
    assert_eq!(listed.status, StatusCode::OK, "{listed:?}");
    let items = listed.body["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(
        items[0]["content"],
        json!({
            "id": adelie,
            "content_type": "movie",
            "external_id": "9000001",
            "title": "Adélie",
            "poster": null,
            "release_date": "2003-10-08",
        })
    );
    assert_eq!(
        items[0]["added_by"],
        json!({ "id": ada.id, "username": "ada", "profile_picture_id": null })
    );
    assert_eq!(listed.body["next_after"], json!(null));
    assert_eq!(holding.status, StatusCode::OK, "{holding:?}");
    assert_eq!(holding.body, json!([id]));
    assert_eq!(removed.status, StatusCode::NO_CONTENT, "{removed:?}");
    assert_eq!(emptied.body, json!({ "items": [], "next_after": null }));
}

#[database_test]
async fn refuses_view_access_strangers_and_unknown_contents(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let remy = support::create_user(&db, "remy").await;
    let eve = support::create_user(&db, "eve").await;
    let adelie = support::create_content(&db, ContentType::Movie, "9000001", "Adélie", None).await;
    let mut ada_browser = Client::new(&db).await;
    ada_browser.sign_in(&ada).await;
    let mut remy_browser = Client::new(&db).await;
    remy_browser.sign_in(&remy).await;
    let mut eve_browser = Client::new(&db).await;
    eve_browser.sign_in(&eve).await;
    let created = ada_browser
        .post("/api/playlists", json!({ "name": "Weekend" }))
        .await;
    let id = created.body["id"].as_str().unwrap().to_owned();
    ada_browser
        .put(
            &format!("/api/playlists/{id}/access"),
            json!([{ "user_id": remy.id, "access": "view" }]),
        )
        .await;
    let item_path = format!("/api/playlists/{id}/items/{adelie}");
    let unknown_content = "01a25e9b-0000-7000-8000-000000000000";

    let added_by_viewer = remy_browser.put(&item_path, json!(null)).await;
    let removed_by_viewer = remy_browser.delete(&item_path).await;
    let listed_by_viewer = remy_browser
        .get(&format!("/api/playlists/{id}/items"))
        .await;
    let added_by_stranger = eve_browser.put(&item_path, json!(null)).await;
    let listed_by_stranger = eve_browser.get(&format!("/api/playlists/{id}/items")).await;
    let added_unknown = ada_browser
        .put(
            &format!("/api/playlists/{id}/items/{unknown_content}"),
            json!(null),
        )
        .await;

    assert_eq!(
        added_by_viewer.status,
        StatusCode::FORBIDDEN,
        "{added_by_viewer:?}"
    );
    assert_eq!(added_by_viewer.body["code"], "not_allowed");
    assert_eq!(removed_by_viewer.status, StatusCode::FORBIDDEN);
    assert_eq!(listed_by_viewer.status, StatusCode::OK);
    assert_eq!(added_by_stranger.status, StatusCode::NOT_FOUND);
    assert_eq!(added_by_stranger.body["code"], "playlist_not_found");
    assert_eq!(listed_by_stranger.status, StatusCode::NOT_FOUND);
    assert_eq!(
        added_unknown.status,
        StatusCode::NOT_FOUND,
        "{added_unknown:?}"
    );
    assert_eq!(added_unknown.body["code"], "content_not_found");
}

#[database_test]
async fn tells_which_search_results_it_holds(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let paper_comet =
        support::create_content(&db, ContentType::Movie, "9000003", "The Paper Comet", None).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;
    let created = browser
        .post("/api/playlists", json!({ "name": "Weekend" }))
        .await;
    let id = created.body["id"].as_str().unwrap().to_owned();
    browser
        .put(
            &format!("/api/playlists/{id}/items/{paper_comet}"),
            json!(null),
        )
        .await;

    let held = browser
        .get(&format!(
            "/api/playlists/{id}/held?ids=movie:9000003&ids=tv_show:9000003&ids=book:42"
        ))
        .await;
    let none_asked = browser.get(&format!("/api/playlists/{id}/held")).await;
    let malformed = browser
        .get(&format!("/api/playlists/{id}/held?ids=9000003"))
        .await;

    assert_eq!(held.status, StatusCode::OK, "{held:?}");
    assert_eq!(
        held.body,
        json!([{ "content_type": "movie", "external_id": "9000003", "content_id": paper_comet }])
    );
    assert_eq!(none_asked.body, json!([]));
    assert_eq!(malformed.status, StatusCode::BAD_REQUEST, "{malformed:?}");
    assert_eq!(malformed.body["code"], "invalid_request");
}
