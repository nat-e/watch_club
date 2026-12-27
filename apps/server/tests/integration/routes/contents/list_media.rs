use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club::domain::contents::ContentType;
use watch_club_test_macros::database_test;

use crate::support::{self, Client, FakeTmdb};

#[database_test]
async fn lists_the_episodes_of_a_tv_show_in_order(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let mut browser = Client::with_metadata_providers(&db, tmdb.metadata_providers()).await;
    browser.sign_in(&user).await;
    let tv_show = browser.get("/api/contents/tv_show/9000002").await;
    let content_id = tv_show.body["id"].as_str().unwrap();

    let response = browser
        .get(&format!("/api/contents/{content_id}/media"))
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    let episodes = response.body.as_array().unwrap();
    assert_eq!(episodes.len(), 5);
    let mut episode = episodes[0].clone();
    assert!(episode["id"].is_string(), "{episode}");
    assert_eq!(episode["image"][0]["width"], 92);
    for field in ["id", "image", "overview"] {
        episode.as_object_mut().unwrap().remove(field);
    }
    assert_eq!(
        episode,
        json!({
            "group_number": 1,
            "number_in_group": 1,
            "title": "2:34:56",
            "release_date": "2017-03-07",
            "runtime_seconds": 3120,
            "is_in_library": false,
        })
    );
}

#[database_test]
async fn lists_the_specials_of_a_tv_show_after_its_seasons(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let tv_show_id = support::create_content(
        &db,
        ContentType::TvShow,
        "9000004",
        "Corner Booth",
        Some("1996-10-03"),
    )
    .await;
    support::add_episodes(
        &db,
        tv_show_id,
        &[
            (0, 1, "The Making Of"),
            (1, 1, "The Pilot"),
            (2, 1, "The Morning After"),
        ],
    )
    .await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser
        .get(&format!("/api/contents/{tv_show_id}/media"))
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    let seasons: Vec<_> = response
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|episode| episode["group_number"].clone())
        .collect();
    assert_eq!(seasons, [json!(1), json!(2), json!(0)]);
}

#[database_test]
async fn lists_nothing_for_a_content_that_isnt_saved(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser
        .get("/api/contents/01a1f51d-b4d0-7612-b428-7d695b6a08c4/media")
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(response.body, json!([]));
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let response = Client::new(&db)
        .await
        .get("/api/contents/01a1f51d-b4d0-7612-b428-7d695b6a08c4/media")
        .await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}
