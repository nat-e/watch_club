use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::net::TcpListener;
use watch_club::{AppContext, db::Pool, utils::encryption::EncryptedSecret};
use watch_club_test_macros::database_test;

use crate::support::{self, Client, FakeMailServer, fake_mail_server::MAIL_PASSWORD};

const URI: &str = "/api/instance/mail-server";

/// Returns the password of the mail server, decrypted.
async fn saved_password(db: &Pool) -> String {
    use secrecy::ExposeSecret;

    let encrypted: EncryptedSecret =
        sqlx::query_scalar!(r#"SELECT password_encrypted AS "password!" FROM mail_server"#)
            .fetch_one(db)
            .await
            .unwrap();
    let password = support::encryption_key().decrypt(&encrypted).unwrap();
    password.expose_secret().to_owned()
}

/// Returns the settings with this value in place of the one of `key`.
fn with(mut settings: Value, key: &str, value: Value) -> Value {
    settings[key] = value;
    settings
}

#[database_test]
async fn saves_the_settings_once_the_mail_server_takes_them(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mail_server = FakeMailServer::start().await;
    let mut admin_browser = support::admin_browser(&db).await;
    let settings = with(mail_server.settings(), "host", json!(" 127.0.0.1 "));
    let settings = with(
        settings,
        "sender_address",
        json!(" Books@WatchClub.Example"),
    );

    let saved = admin_browser.put(URI, settings).await;

    assert_eq!(saved.status, StatusCode::NO_CONTENT, "{saved:?}");
    let settings = admin_browser.get(URI).await.body;
    assert_eq!(settings["host"], "127.0.0.1");
    assert_eq!(settings["sender_address"], "books@watchclub.example");
    assert_eq!(saved_password(&db).await, MAIL_PASSWORD);
    assert!(mail_server.emails().is_empty());
}

#[database_test]
async fn saves_a_mail_server_without_signing_in(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mail_server = FakeMailServer::start().await;
    let mut admin_browser = support::admin_browser(&db).await;
    let settings = with(mail_server.settings(), "credentials", Value::Null);

    let saved = admin_browser.put(URI, settings).await;

    assert_eq!(saved.status, StatusCode::NO_CONTENT, "{saved:?}");
    let username = &admin_browser.get(URI).await.body["username"];
    assert_eq!(username, &Value::Null);
}

#[database_test]
async fn keeps_the_saved_password_without_another_one(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mail_server = FakeMailServer::start().await;
    let mut admin_browser = support::admin_browser(&db).await;
    let without_password = with(
        mail_server.settings(),
        "credentials",
        json!({ "username": "books" }),
    );
    let renamed = with(
        without_password.clone(),
        "sender_address",
        json!("library@watchclub.example"),
    );

    let missing = admin_browser.put(URI, without_password).await;
    admin_browser.put(URI, mail_server.settings()).await;
    let kept = admin_browser.put(URI, renamed).await;

    assert_eq!(missing.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(missing.body["code"], "password_required");
    assert_eq!(kept.status, StatusCode::NO_CONTENT, "{kept:?}");
    assert_eq!(saved_password(&db).await, MAIL_PASSWORD);
    let sender_address = &admin_browser.get(URI).await.body["sender_address"];
    assert_eq!(sender_address, "library@watchclub.example");
}

#[database_test]
async fn refuses_a_saved_password_that_another_key_encrypted(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mail_server = FakeMailServer::start().await;
    let mut admin_browser = support::admin_browser(&db).await;
    admin_browser.put(URI, mail_server.settings()).await;
    let mut browser_after_new_key = Client::with_context(AppContext {
        encryption_key: support::another_encryption_key(),
        ..support::app_context(&db).await
    });
    // The new key signs the User in again
    let admin = json!({ "username": "admin", "password": support::PASSWORD });
    browser_after_new_key.post("/api/auth/login", admin).await;

    let settings = browser_after_new_key.get(URI).await;
    let refused = browser_after_new_key
        .put(
            URI,
            with(
                mail_server.settings(),
                "credentials",
                json!({ "username": "books" }),
            ),
        )
        .await;

    assert_eq!(settings.body["username"], "books", "{settings:?}");
    assert_eq!(refused.body["code"], "credentials_refused", "{refused:?}");
}

#[database_test]
async fn says_what_is_wrong_and_keeps_the_last_settings(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mail_server = FakeMailServer::start().await;
    let mut admin_browser = support::admin_browser(&db).await;
    admin_browser.put(URI, mail_server.settings()).await;
    let saved = admin_browser.get(URI).await.body;
    let valid = mail_server.settings();
    // Nothing answers there once the listener is dropped
    let closed_port = {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        listener.local_addr().unwrap().port()
    };

    for (settings, code) in [
        (
            with(
                valid.clone(),
                "sender_address",
                json!("Books <b@a.example>"),
            ),
            "sender_address_invalid",
        ),
        (with(valid.clone(), "host", json!("  ")), "host_empty"),
        (
            with(valid.clone(), "host", json!("not a host")),
            "connection_failed",
        ),
        (
            with(valid.clone(), "port", json!(closed_port)),
            "connection_failed",
        ),
        // The fake one doesn't encrypt
        (
            with(valid.clone(), "security", json!("starttls")),
            "connection_failed",
        ),
        (
            with(
                valid,
                "credentials",
                json!({ "username": "books", "password": "wrong" }),
            ),
            "credentials_refused",
        ),
    ] {
        let refused = admin_browser.put(URI, settings).await;

        assert_eq!(
            refused.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{refused:?}"
        );
        assert_eq!(refused.body["code"], code);
    }
    assert_eq!(admin_browser.get(URI).await.body, saved);
    assert_eq!(saved_password(&db).await, MAIL_PASSWORD);
}
