use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club_test_macros::database_test;

use crate::support;

const URI: &str = "/api/me/kindles";

#[database_test]
async fn connects_a_kindle_with_or_without_a_name(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = support::user_browser(&db, "ada").await;

    let unnamed = browser
        .post(
            URI,
            json!({ "address": " Ada_1@Kindle.com ", "name": null }),
        )
        .await;
    let named = browser
        .post(
            URI,
            json!({ "address": "ada_2@free.kindle.com", "name": " Scribe " }),
        )
        .await;

    assert_eq!(unnamed.status, StatusCode::CREATED, "{unnamed:?}");
    assert_eq!(unnamed.body["name"], "Kindle");
    assert_eq!(unnamed.body["address"], "ada_1@kindle.com");
    assert_eq!(named.status, StatusCode::CREATED, "{named:?}");
    assert_eq!(named.body["name"], "Scribe");
    let kindles = browser.get(URI).await;
    assert_eq!(kindles.body["kindles"], json!([unnamed.body, named.body]));
}

#[database_test]
async fn refuses_an_address_or_a_name_that_breaks_the_rules(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = support::user_browser(&db, "ada").await;

    for (address, name, code) in [
        ("ada@example.com", "Kindle", "address_invalid"),
        ("Ada <ada@kindle.com>", "Kindle", "address_invalid"),
        ("ada@example.com\n@kindle.com", "Kindle", "address_invalid"),
        ("ada@kindle.com", "  ", "name_empty"),
        (
            "ada@kindle.com",
            "A name of more than 30 characters",
            "name_too_long",
        ),
    ] {
        let refused = browser
            .post(URI, json!({ "address": address, "name": name }))
            .await;

        assert_eq!(
            refused.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{refused:?}"
        );
        assert_eq!(refused.body["code"], code);
    }
    assert_eq!(browser.get(URI).await.body["kindles"], json!([]));
}

#[database_test]
async fn refuses_the_same_address_twice_for_one_user_only(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut ada_browser = support::user_browser(&db, "ada").await;
    let mut bob_browser = support::user_browser(&db, "bob").await;
    support::connect_kindle(&mut ada_browser, "family@kindle.com").await;

    let again = ada_browser
        .post(URI, json!({ "address": "Family@kindle.com", "name": "2" }))
        .await;
    let for_bob = bob_browser
        .post(URI, json!({ "address": "family@kindle.com", "name": null }))
        .await;

    assert_eq!(again.status, StatusCode::UNPROCESSABLE_ENTITY, "{again:?}");
    assert_eq!(again.body["code"], "already_connected");
    assert_eq!(for_bob.status, StatusCode::CREATED, "{for_bob:?}");
}
