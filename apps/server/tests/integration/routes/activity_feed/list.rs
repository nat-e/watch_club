use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club::domain::{
    accounts::users::UserId,
    contents::{ContentId, ContentType},
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn lists_what_everyone_finished_in_the_users_language_by_page(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let remy = support::create_user(&db, "remy").await;
    let tv_show =
        support::create_content(&db, ContentType::TvShow, "9000101", "Example Show", None).await;
    let poster = json!([{ "url": "https://example.com/show.jpg", "width": 300, "height": 450 }]);
    sqlx::query!(
        r#"
        UPDATE content_localizations
        SET title = 'Série exemple', poster = $2
        WHERE content_id = $1 AND locale = 'fr-FR'
        "#,
        tv_show as ContentId,
        poster,
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE users SET locale = 'fr-FR' WHERE id = $1",
        ada.id as UserId
    )
    .execute(&db)
    .await
    .unwrap();
    let episode = support::add_released_season(&db, tv_show, 1).await[0];
    support::add_media_to_library(&db, episode).await;
    let media_file_id = support::media_file_of(&db, episode).await;
    // Eight older entries of Ada's, so that a page follows
    sqlx::query!(
        r#"
        WITH entries AS (
            INSERT INTO feed_entries (user_id, started_at, latest_at)
            SELECT $1, now() - interval '1 day', now() - interval '1 day'
            FROM generate_series(1, 8)
            RETURNING id
        )
        INSERT INTO feed_events (feed_entry_id, media_id)
        SELECT id, $2
        FROM entries
        "#,
        ada.id as UserId,
        episode as _,
    )
    .execute(&db)
    .await
    .unwrap();
    let mut remys_browser = Client::with_context(context.clone());
    remys_browser.sign_in(&remy).await;
    let played = support::play(&mut remys_browser, support::PHONE, media_file_id).await;
    let screen_token = support::screen_token(&played);
    support::save_position(&mut remys_browser, screen_token, media_file_id, 7_000.0).await;
    let mut adas_browser = Client::with_context(context);
    adas_browser.sign_in(&ada).await;

    let mut first = adas_browser.get("/api/activity-feed").await;
    let after = first.body["next_after"].as_str().unwrap().to_owned();
    let second = adas_browser
        .get(&format!("/api/activity-feed?after={after}"))
        .await;

    assert_eq!(first.status, StatusCode::OK, "{first:?}");
    assert_eq!(first.body["entries"].as_array().unwrap().len(), 8);
    assert_eq!(first.body["entries"][1]["user"]["username"], "ada");
    // The ID and the time come from the database, so only their presence shows here
    let entry = first.body["entries"][0].as_object_mut().unwrap();
    for field in ["id", "latest_at"] {
        assert!(entry.remove(field).unwrap().is_string(), "{field}");
    }
    assert_eq!(
        Value::Object(entry.clone()),
        json!({
            "user": { "id": remy.id, "username": "remy", "profile_picture_id": null },
            "contents": [{
                "id": tv_show,
                "content_type": "tv_show",
                "external_id": "9000101",
                "title": "Série exemple",
                "poster": poster,
                "media": [{ "group_number": 1, "number_in_group": 1 }],
            }],
            "content_count": 1,
        })
    );
    assert_eq!(second.status, StatusCode::OK, "{second:?}");
    assert_eq!(second.body["entries"].as_array().unwrap().len(), 1);
    assert_eq!(second.body["next_after"], Value::Null);
}

#[database_test]
async fn refuses_an_invalid_cursor(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    let response = browser.get("/api/activity-feed?after=yesterday").await;

    assert_eq!(response.status, StatusCode::BAD_REQUEST, "{response:?}");
    assert_eq!(response.body["code"], "invalid_request");
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);

    let response = Client::new(&db).await.get("/api/activity-feed").await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}
