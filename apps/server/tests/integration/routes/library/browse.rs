use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club::domain::{
    accounts::preferences::{self, Locale, UserPreferences},
    contents::{ContentId, ContentType},
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

/// Saves a Movie with these genres, brings it into the Library, and returns its ID.
async fn add_movie(
    db: &watch_club::db::Pool,
    external_id: &str,
    title: &str,
    genres: &str,
) -> ContentId {
    let content_id = support::create_content(
        db,
        ContentType::Movie,
        external_id,
        title,
        Some("2001-04-25"),
    )
    .await;
    sqlx::query!(
        r#"
        UPDATE contents
        SET genres = string_to_array($2, ',')::genre[], rating = 7.9, original_language = 'fr'
        WHERE id = $1
        "#,
        content_id as ContentId,
        genres,
    )
    .execute(db)
    .await
    .unwrap();
    support::add_to_library(db, content_id).await;
    content_id
}

#[database_test]
async fn returns_a_page_of_the_library_in_the_users_locale(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    preferences::save(
        &support::app_context(&db).await,
        user.id,
        &UserPreferences::new(Locale::FrFr),
    )
    .await
    .unwrap();
    let amelie = add_movie(&db, "194", "Amélie", "comedy,romance").await;
    let brazil = add_movie(&db, "68", "Brazil", "drama").await;
    add_movie(&db, "1018", "Mulholland Drive", "thriller").await;
    sqlx::query!(
        r#"
        UPDATE content_localizations
        SET title = 'Le Fabuleux Destin d''Amélie Poulain'
        WHERE content_id = $1 AND locale = 'fr-FR'
        "#,
        amelie as ContentId,
    )
    .execute(&db)
    .await
    .unwrap();
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser
        .get("/api/library?content_type=movie&genres=comedy&genres=drama&sort=title")
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(
        response.body,
        json!({
            "contents": [
                {
                    "id": brazil,
                    "content_type": "movie",
                    "external_id": "68",
                    "title": "Brazil",
                    "poster": null,
                    "release_date": "2001-04-25",
                    "rating": 7.9,
                    "original_language": "fr",
                },
                {
                    "id": amelie,
                    "content_type": "movie",
                    "external_id": "194",
                    "title": "Le Fabuleux Destin d'Amélie Poulain",
                    "poster": null,
                    "release_date": "2001-04-25",
                    "rating": 7.9,
                    "original_language": "fr",
                },
            ],
            "next_after": null,
        })
    );
}

#[database_test]
async fn returns_the_page_after_a_content(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let amelie = add_movie(&db, "194", "Amélie", "comedy").await;
    add_movie(&db, "68", "Brazil", "drama").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser
        .get(&format!(
            "/api/library?content_type=movie&sort=title&after={amelie}"
        ))
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(response.body["contents"][0]["title"], "Brazil");
    assert_eq!(response.body["contents"].as_array().unwrap().len(), 1);
}

#[database_test]
async fn refuses_an_unknown_genre(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser
        .get("/api/library?content_type=movie&genres=nouvelle_vague")
        .await;

    assert_eq!(response.status, StatusCode::BAD_REQUEST);
    assert_eq!(response.body["code"], "invalid_request");
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let response = Client::new(&db)
        .await
        .get("/api/library?content_type=movie")
        .await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}
