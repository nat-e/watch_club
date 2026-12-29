use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club_test_macros::database_test;

use crate::support;

const URI: &str = "/api/me/kindles";

#[database_test]
async fn changes_the_name_and_the_address(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = support::user_browser(&db, "ada").await;
    let id = support::connect_kindle(&mut browser, "ada@kindle.com").await;

    let updated = browser
        .put(
            &format!("{URI}/{id}"),
            json!({ "address": "Ada_2@kindle.com", "name": " Scribe " }),
        )
        .await;

    assert_eq!(updated.status, StatusCode::NO_CONTENT, "{updated:?}");
    assert_eq!(
        browser.get(URI).await.body["kindles"],
        json!([{ "id": id, "name": "Scribe", "address": "ada_2@kindle.com" }]),
    );
}

#[database_test]
async fn refuses_what_breaks_the_rules_and_another_kindles_address(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = support::user_browser(&db, "ada").await;
    let id = support::connect_kindle(&mut browser, "ada@kindle.com").await;
    support::connect_kindle(&mut browser, "ada_2@kindle.com").await;

    for (address, name, code) in [
        ("ada@example.com", "Kindle", "address_invalid"),
        ("ada@kindle.com\r\nBcc: bob", "Kindle", "address_invalid"),
        ("ada@kindle.com", "", "name_empty"),
        ("ada_2@kindle.com", "Kindle", "already_connected"),
    ] {
        let body = json!({ "address": address, "name": name });
        let refused = browser.put(&format!("{URI}/{id}"), body).await;

        assert_eq!(
            refused.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{refused:?}"
        );
        assert_eq!(refused.body["code"], code);
    }
    let kindles = browser.get(URI).await.body;
    assert_eq!(kindles["kindles"][0]["address"], "ada@kindle.com");
}

#[database_test]
async fn does_not_find_another_users_kindle(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut ada_browser = support::user_browser(&db, "ada").await;
    let mut bob_browser = support::user_browser(&db, "bob").await;
    let id = support::connect_kindle(&mut ada_browser, "ada@kindle.com").await;

    let updated = bob_browser
        .put(
            &format!("{URI}/{id}"),
            json!({ "address": "bob@kindle.com", "name": "Mine" }),
        )
        .await;

    assert_eq!(updated.status, StatusCode::NOT_FOUND, "{updated:?}");
    assert_eq!(updated.body["code"], "not_found");
    let kindles = ada_browser.get(URI).await.body;
    assert_eq!(kindles["kindles"][0]["address"], "ada@kindle.com");
}
