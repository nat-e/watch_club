use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

const PATH: &str = "/api/me/playback-session/commands";

#[database_test]
async fn answers_a_user_without_a_connected_screen(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    let refused = browser.post(PATH, json!({ "kind": "pause" })).await;
    let unknown = browser.post(PATH, json!({ "kind": "rewind" })).await;
    let nowhere = browser
        .post(PATH, json!({ "kind": "seek", "position_seconds": -1.0 }))
        .await;
    let up_next = browser.get("/api/me/playback-session/up-next").await;

    assert_eq!(refused.status, StatusCode::CONFLICT, "{refused:?}");
    assert_eq!(refused.body["code"], "no_screen");
    assert_eq!(unknown.status, StatusCode::BAD_REQUEST, "{unknown:?}");
    assert_eq!(nowhere.status, StatusCode::BAD_REQUEST, "{nowhere:?}");
    assert_eq!(nowhere.body["code"], "invalid_request");
    assert_eq!(up_next.status, StatusCode::OK, "{up_next:?}");
    assert_eq!(up_next.body, json!([]));
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = Client::new(&db).await;

    let command = browser.post(PATH, json!({ "kind": "pause" })).await;
    let up_next = browser.get("/api/me/playback-session/up-next").await;

    assert_eq!(command.status, StatusCode::UNAUTHORIZED, "{command:?}");
    assert_eq!(up_next.status, StatusCode::UNAUTHORIZED, "{up_next:?}");
}
