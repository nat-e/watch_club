use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club::domain::contents::{ContentId, ContentType};
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn returns_the_choices_of_the_content_types_filters(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let adelie = support::create_content(
        &db,
        ContentType::Movie,
        "9000001",
        "Adélie",
        Some("2003-10-08"),
    )
    .await;
    sqlx::query!(
        r#"
        UPDATE contents
        SET genres = '{comedy,romance}', original_language = 'fr'
        WHERE id = $1
        "#,
        adelie as ContentId,
    )
    .execute(&db)
    .await
    .unwrap();
    support::add_to_library(&db, adelie).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser
        .get("/api/library/filter-choices?content_type=movie")
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(
        response.body,
        json!({
            "genres": ["comedy", "romance"],
            "decades": [2000],
            "original_languages": ["fr"],
        })
    );
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let response = Client::new(&db)
        .await
        .get("/api/library/filter-choices?content_type=movie")
        .await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}
