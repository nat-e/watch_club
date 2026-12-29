use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club_test_macros::database_test;

use crate::support::{self, FakeMailServer};

const URI: &str = "/api/instance/mail-server";

#[database_test]
async fn keeps_the_kindles_for_when_it_is_on_again(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mail_server = FakeMailServer::start().await;
    let mut browser = support::admin_browser(&db).await;
    browser.put(URI, mail_server.settings()).await;
    let kindle = json!({ "address": "ada@kindle.com", "name": null });
    browser.post("/api/me/kindles", kindle).await;
    let kindles_before = browser.get("/api/me/kindles").await.body;

    let turned_off = browser.delete(URI).await;
    let turned_off_again = browser.delete(URI).await;

    assert_eq!(turned_off.status, StatusCode::NO_CONTENT, "{turned_off:?}");
    assert_eq!(turned_off_again.status, StatusCode::NO_CONTENT);
    assert_eq!(browser.get(URI).await.body, Value::Null);
    let kindles_while_off = browser.get("/api/me/kindles").await.body;
    assert_eq!(kindles_while_off["sender_address"], Value::Null);
    assert_eq!(kindles_while_off["kindles"], kindles_before["kindles"]);

    browser.put(URI, mail_server.settings()).await;
    assert_eq!(browser.get("/api/me/kindles").await.body, kindles_before);
}
