use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club_test_macros::database_test;

use crate::support::{self, Client, FakeMailServer, fake_mail_server::MAIL_PASSWORD};

const URI: &str = "/api/instance/mail-server";

#[database_test]
async fn gives_the_settings_without_the_password(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mail_server = FakeMailServer::start().await;
    let mut admin_browser = support::admin_browser(&db).await;

    let before = admin_browser.get(URI).await;
    admin_browser.put(URI, mail_server.settings()).await;
    let after = admin_browser.get(URI).await;

    assert_eq!(before.status, StatusCode::OK, "{before:?}");
    assert_eq!(before.body, Value::Null);
    assert_eq!(
        after.body,
        json!({
            "sender_address": "books@watchclub.example",
            "host": "127.0.0.1",
            "port": mail_server.settings()["port"],
            "security": "none",
            "username": "books",
        }),
    );
    assert!(!String::from_utf8_lossy(&after.bytes).contains(MAIL_PASSWORD));
}

#[database_test]
async fn keeps_the_mail_server_to_the_instance_administrator(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mail_server = FakeMailServer::start().await;
    support::admin_browser(&db)
        .await
        .put(URI, mail_server.settings())
        .await;
    let ada = support::create_user(&db, "ada").await;
    let mut ada_browser = Client::new(&db).await;
    ada_browser.sign_in(&ada).await;
    let mut visitor = Client::new(&db).await;

    for (browser, status) in [
        (&mut ada_browser, StatusCode::FORBIDDEN),
        (&mut visitor, StatusCode::UNAUTHORIZED),
    ] {
        assert_eq!(browser.get(URI).await.status, status);
        assert_eq!(
            browser.put(URI, mail_server.settings()).await.status,
            status
        );
        assert_eq!(browser.delete(URI).await.status, status);
    }
}
