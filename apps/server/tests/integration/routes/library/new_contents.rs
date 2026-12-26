use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club::{
    db::Pool,
    domain::{
        accounts::preferences::{self, Locale, UserPreferences},
        contents::{ContentId, ContentType},
        library::media_files,
    },
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client, Response};

/// Saves a Content of the type, with a TV Show Episode for a TV Show, brings it into the Library,
/// and returns its ID.
async fn add(db: &Pool, content_type: ContentType, external_id: &str, title: &str) -> ContentId {
    let content_id = support::create_content(db, content_type, external_id, title, None).await;
    if content_type == ContentType::TvShow {
        support::add_episodes(db, content_id, &[(1, 1, "Pilot")]).await;
    }
    support::add_to_library(db, content_id).await;
    content_id
}

/// Returns what's new in the Library for a new User in this Locale.
async fn new_contents(db: &Pool, locale: Locale) -> Response {
    let user = support::create_user(db, "ada").await;
    preferences::save(
        &support::app_context(db).await,
        user.id,
        &UserPreferences::new(locale),
    )
    .await
    .unwrap();
    let mut browser = Client::new(db).await;
    browser.sign_in(&user).await;

    let response = browser.get("/api/library/new").await;
    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    response
}

/// Returns the titles of a list of the response, such as its `books`.
fn titles<'a>(response: &'a Response, list: &str) -> Vec<&'a str> {
    response.body[list]
        .as_array()
        .unwrap()
        .iter()
        .map(|content: &Value| content["title"].as_str().unwrap())
        .collect()
}

#[database_test]
async fn lists_the_last_added_first_with_movies_and_tv_shows_together(db: PgPool) {
    let db = watch_club::db::instrument(db);
    add(&db, ContentType::Movie, "9000001", "Adélie").await;
    add(&db, ContentType::Book, "9000002", "Sandglass").await;
    add(&db, ContentType::TvShow, "9000003", "Cinder Cove").await;
    add(&db, ContentType::SportsEvent, "9000004", "Harbor Cup").await;
    add(&db, ContentType::Movie, "9000005", "Brambles").await;
    add(&db, ContentType::SportsEvent, "9000006", "Summit Cup").await;

    let response = new_contents(&db, Locale::EnUs).await;

    assert_eq!(
        titles(&response, "movies_and_tv_shows"),
        ["Brambles", "Cinder Cove", "Adélie"]
    );
    assert_eq!(
        titles(&response, "sports_events"),
        ["Summit Cup", "Harbor Cup"]
    );
    assert_eq!(titles(&response, "books"), ["Sandglass"]);
}

#[database_test]
async fn lists_the_12_latest(db: PgPool) {
    let db = watch_club::db::instrument(db);
    for number in 1..=13 {
        let external_id = (9_000_000 + number).to_string();
        let title = format!("Movie {number}");
        add(&db, ContentType::Movie, &external_id, &title).await;
    }

    let response = new_contents(&db, Locale::EnUs).await;

    let latest: Vec<String> = (2..=13)
        .rev()
        .map(|number| format!("Movie {number}"))
        .collect();
    assert_eq!(titles(&response, "movies_and_tv_shows"), latest);
}

#[database_test]
async fn leaves_out_what_is_not_in_the_library(db: PgPool) {
    let db = watch_club::db::instrument(db);
    add(&db, ContentType::Movie, "9000001", "Adélie").await;
    support::create_content(&db, ContentType::Movie, "9000002", "Brambles", None).await;
    // Joined the Library, then lost its only Media File
    let removed = add(&db, ContentType::Movie, "9000003", "Corvée").await;
    let media_id = support::media_ids(&db, removed).await[0];
    media_files::delete_media_file(
        &support::app_context(&db).await,
        support::media_file_of(&db, media_id).await,
    )
    .await
    .unwrap();

    let response = new_contents(&db, Locale::EnUs).await;

    assert_eq!(titles(&response, "movies_and_tv_shows"), ["Adélie"]);
}

#[database_test]
async fn returns_the_texts_in_the_users_locale(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let adelie = add(&db, ContentType::Movie, "9000001", "Adélie").await;
    sqlx::query!(
        r#"
        UPDATE content_localizations
        SET title = 'Le Phare d''Adélie Marchand'
        WHERE content_id = $1 AND locale = 'fr-FR'
        "#,
        adelie as ContentId,
    )
    .execute(&db)
    .await
    .unwrap();

    let response = new_contents(&db, Locale::FrFr).await;

    assert_eq!(
        titles(&response, "movies_and_tv_shows"),
        ["Le Phare d'Adélie Marchand"]
    );
}

#[database_test]
async fn returns_empty_lists_when_the_library_is_empty(db: PgPool) {
    let db = watch_club::db::instrument(db);

    let response = new_contents(&db, Locale::EnUs).await;

    assert_eq!(
        response.body,
        json!({"movies_and_tv_shows": [], "sports_events": [], "books": []})
    );
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);

    let response = Client::new(&db).await.get("/api/library/new").await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}
