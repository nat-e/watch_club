use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club_test_macros::database_test;

use crate::support::{self, Client, FakeMailServer};

const URI: &str = "/api/me/kindles";

#[database_test]
async fn gives_the_sender_address_once_there_is_a_mail_server(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = support::user_browser(&db, "ada").await;

    let before = browser.get(URI).await;
    support::set_up_mail_server(&db, &FakeMailServer::start().await).await;
    let after = browser.get(URI).await;

    assert_eq!(before.status, StatusCode::OK, "{before:?}");
    assert_eq!(
        before.body,
        json!({ "sender_address": null, "kindles": [] })
    );
    assert_eq!(after.body["sender_address"], "books@watchclub.example");
}

#[database_test]
async fn hides_the_kindles_of_other_users(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut ada_browser = support::user_browser(&db, "ada").await;
    let mut admin_browser = support::admin_browser(&db).await;
    support::connect_kindle(&mut ada_browser, "ada@kindle.com").await;

    let for_admin = admin_browser.get(URI).await;
    let for_visitor = Client::new(&db).await.get(URI).await;

    assert_eq!(for_admin.body["kindles"], json!([]));
    assert_eq!(for_visitor.status, StatusCode::UNAUTHORIZED);
    assert_eq!(for_visitor.body["kindles"], Value::Null);
}
