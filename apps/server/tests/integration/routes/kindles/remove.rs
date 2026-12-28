use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club_test_macros::database_test;

use crate::support;

const URI: &str = "/api/me/kindles";

#[database_test]
async fn removes_only_the_users_own_kindle(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut ada_browser = support::user_browser(&db, "ada").await;
    let mut bob_browser = support::user_browser(&db, "bob").await;
    let id = support::connect_kindle(&mut ada_browser, "ada@kindle.com").await;
    let uri = format!("{URI}/{id}");

    let by_bob = bob_browser.delete(&uri).await;
    let kindles_after_bob = ada_browser.get(URI).await.body;
    let by_ada = ada_browser.delete(&uri).await;
    let again = ada_browser.delete(&uri).await;

    assert_eq!(by_bob.status, StatusCode::NOT_FOUND, "{by_bob:?}");
    assert_eq!(by_bob.body["code"], "not_found");
    assert_eq!(kindles_after_bob["kindles"][0]["id"], id);
    assert_eq!(by_ada.status, StatusCode::NO_CONTENT, "{by_ada:?}");
    assert_eq!(again.status, StatusCode::NOT_FOUND, "{again:?}");
    assert_eq!(ada_browser.get(URI).await.body["kindles"], json!([]));
}
