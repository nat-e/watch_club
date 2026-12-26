use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club::domain::{
    accounts::{
        preferences::{self, Locale, UserPreferences},
        users,
    },
    contents::{ContentId, ContentType},
    watch_progress::{self, WatchedScope},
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
        Some("2003-10-08"),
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
    let adelie = add_movie(&db, "9000001", "Adélie", "comedy,romance").await;
    let brambles = add_movie(&db, "9000006", "Brambles", "drama").await;
    add_movie(&db, "9000010", "Mulberry Crossing", "thriller").await;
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
                    "id": brambles,
                    "content_type": "movie",
                    "external_id": "9000006",
                    "title": "Brambles",
                    "poster": null,
                    "release_date": "2003-10-08",
                    "rating": 7.9,
                    "original_language": "fr",
                    "recommenders": [],
                },
                {
                    "id": adelie,
                    "content_type": "movie",
                    "external_id": "9000001",
                    "title": "Le Phare d'Adélie Marchand",
                    "poster": null,
                    "release_date": "2003-10-08",
                    "rating": 7.9,
                    "original_language": "fr",
                    "recommenders": [],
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
    let adelie = add_movie(&db, "9000001", "Adélie", "comedy").await;
    add_movie(&db, "9000006", "Brambles", "drama").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser
        .get(&format!(
            "/api/library?content_type=movie&sort=title&after={adelie}"
        ))
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(response.body["contents"][0]["title"], "Brambles");
    assert_eq!(response.body["contents"].as_array().unwrap().len(), 1);
}

#[database_test]
async fn leaves_out_what_the_signed_in_user_watched(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let adelie = add_movie(&db, "9000001", "Adélie", "comedy").await;
    let brambles = add_movie(&db, "9000006", "Brambles", "drama").await;
    for (user, watched) in [(&ada, adelie), (&grace, brambles)] {
        watch_progress::mark(
            &support::app_context(&db).await,
            user.id,
            watched,
            WatchedScope::All,
            true,
        )
        .await
        .unwrap();
    }
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    let response = browser
        .get("/api/library?content_type=movie&not_watched=true")
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(response.body["contents"][0]["title"], "Brambles");
    assert_eq!(response.body["contents"].as_array().unwrap().len(), 1);
}

#[database_test]
async fn keeps_only_what_was_recommended_to_the_signed_in_user_when_asked(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let adelie = add_movie(&db, "9000001", "Adélie", "comedy").await;
    let brambles = add_movie(&db, "9000006", "Brambles", "drama").await;
    support::recommend_content(&db, &grace, adelie, &[&ada], None).await;
    support::recommend_content(&db, &ada, brambles, &[&grace], None).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    let recommended = browser
        .get("/api/library?content_type=movie&recommended=true")
        .await;
    let with_the_filter_off = browser
        .get("/api/library?content_type=movie&recommended=false")
        .await;
    let without_the_filter = browser.get("/api/library?content_type=movie").await;

    assert_eq!(recommended.status, StatusCode::OK, "{recommended:?}");
    assert_eq!(recommended.body["contents"][0]["title"], "Adélie");
    assert_eq!(recommended.body["contents"].as_array().unwrap().len(), 1);
    for response in [with_the_filter_off, without_the_filter] {
        assert_eq!(response.status, StatusCode::OK, "{response:?}");
        assert_eq!(response.body["contents"].as_array().unwrap().len(), 2);
    }
}

#[database_test]
async fn says_who_recommended_each_content_to_the_signed_in_user(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let remy = support::create_user(&db, "remy").await;
    let adelie = add_movie(&db, "9000001", "Adélie", "comedy").await;
    let brambles = add_movie(&db, "9000006", "Brambles", "drama").await;
    add_movie(&db, "9000010", "Mulberry Crossing", "thriller").await;
    support::recommend_content(&db, &grace, adelie, &[&ada], None).await;
    support::recommend_content(&db, &remy, adelie, &[&ada], None).await;
    support::recommend_content(&db, &grace, brambles, &[&ada, &remy], None).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    let response = browser
        .get("/api/library?content_type=movie&sort=title")
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    let grace = json!({"id": grace.id, "username": "grace", "profile_picture_id": null});
    let remy = json!({"id": remy.id, "username": "remy", "profile_picture_id": null});
    let contents = &response.body["contents"];
    assert_eq!(contents[0]["recommenders"], json!([remy, grace]));
    assert_eq!(contents[1]["recommenders"], json!([grace]));
    assert_eq!(contents[2]["recommenders"], json!([]));
}

#[database_test]
async fn keeps_what_only_a_deleted_user_recommended_without_recommenders(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let adelie = add_movie(&db, "9000001", "Adélie", "comedy").await;
    support::recommend_content(&db, &grace, adelie, &[&ada], None).await;
    users::delete(&support::app_context(&db).await, grace.id)
        .await
        .unwrap();
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;

    let response = browser
        .get("/api/library?content_type=movie&recommended=true")
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(response.body["contents"][0]["title"], "Adélie");
    assert_eq!(response.body["contents"][0]["recommenders"], json!([]));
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
