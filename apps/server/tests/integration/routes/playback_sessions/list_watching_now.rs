use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club::domain::{
    accounts::users::UserId,
    contents::{ContentId, ContentType},
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn lists_only_who_watches_what_in_the_users_language(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let remy = support::create_user(&db, "remy").await;
    let movie =
        support::create_content(&db, ContentType::Movie, "9000101", "Example Movie", None).await;
    sqlx::query!(
        r#"
        UPDATE content_localizations
        SET title = 'Film exemple'
        WHERE content_id = $1 AND locale = 'fr-FR'
        "#,
        movie as ContentId,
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
    let media_id = support::add_to_library(&db, movie).await;
    let media_file_id = support::media_file_of(&db, media_id).await;
    let mut remys_browser = Client::with_context(context.clone());
    remys_browser.sign_in(&remy).await;
    support::play(&mut remys_browser, support::PHONE, media_file_id).await;
    support::save_position(&mut remys_browser, support::PHONE, media_file_id, 10.0).await;
    let mut adas_browser = Client::with_context(context);
    adas_browser.sign_in(&ada).await;

    let response = adas_browser.get("/api/watching-now").await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    // Not where he is in it, nor on which Screen or from which file
    assert_eq!(
        response.body,
        json!([{
            "user": { "id": remy.id, "username": "remy", "profile_picture_id": null },
            "content": {
                "id": movie,
                "content_type": "movie",
                "external_id": "9000101",
                "title": "Film exemple",
                "poster": null,
            },
            "media": [{ "group_number": null, "number_in_group": null }],
        }])
    );
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);

    let response = Client::new(&db).await.get("/api/watching-now").await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}
