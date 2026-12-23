use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club::domain::contents::ContentType;
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn lists_what_to_continue_in_the_users_language_then_hides_it(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let tv_show =
        support::create_content(&db, ContentType::TvShow, "9000101", "Example Show", None).await;
    let episodes = support::add_released_season(&db, tv_show, 2).await;
    sqlx::query!(
        r#"
        UPDATE content_localizations
        SET title = 'Série exemple'
        WHERE content_id = $1 AND locale = 'fr-FR'
        "#,
        tv_show as _,
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE users SET locale = 'fr-FR' WHERE id = $1",
        ada.id as _
    )
    .execute(&db)
    .await
    .unwrap();
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;
    browser
        .put(
            &format!("/api/contents/{tv_show}/watched"),
            json!({ "is_watched": true, "scope": { "kind": "media", "media_id": episodes[0] } }),
        )
        .await;

    let listed = browser.get("/api/continue-watching").await;
    let hidden = browser
        .put(
            &format!("/api/contents/{tv_show}/hidden-from-continue-watching"),
            json!({}),
        )
        .await;
    let once_hidden = browser.get("/api/continue-watching").await;

    assert_eq!(listed.status, StatusCode::OK, "{listed:?}");
    assert_eq!(
        listed.body,
        json!([{
            "content": {
                "id": tv_show,
                "content_type": "tv_show",
                "external_id": "9000101",
                "title": "Série exemple",
                "poster": null,
                "backdrop": null,
            },
            "next_media": {
                "id": episodes[1],
                "group_number": 1,
                "number_in_group": 2,
                "is_in_library": false,
                "can_resume": false,
            },
            "percent": null,
            "seconds_left": null,
        }])
    );
    assert_eq!(hidden.status, StatusCode::NO_CONTENT, "{hidden:?}");
    assert_eq!(once_hidden.body, json!([]));
}

#[database_test]
async fn refuses_to_hide_an_unknown_content(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    let response = browser
        .put(
            "/api/contents/01a1f51d-b4d0-7612-b428-7d695b6a08c4/hidden-from-continue-watching",
            json!({}),
        )
        .await;

    assert_eq!(response.status, StatusCode::NOT_FOUND, "{response:?}");
    assert_eq!(response.body["code"], "not_found");
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = Client::new(&db).await;

    let listed = browser.get("/api/continue-watching").await;
    let hidden = browser
        .put(
            "/api/contents/01a1f51d-b4d0-7612-b428-7d695b6a08c4/hidden-from-continue-watching",
            json!({}),
        )
        .await;

    assert_eq!(listed.status, StatusCode::UNAUTHORIZED);
    assert_eq!(hidden.status, StatusCode::UNAUTHORIZED);
}
