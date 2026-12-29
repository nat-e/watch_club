use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club::domain::{
    accounts::preferences::{self, Locale, UserPreferences},
    contents::ContentType,
};
use watch_club_test_macros::database_test;
use wiremock::{
    Mock, ResponseTemplate,
    matchers::{method, path, query_param},
};

use crate::support::{
    self, Client, FakeHardcover, FakeSportarr, FakeTmdb, fake_hardcover, fake_sportarr,
    fake_tmdb::fixture,
};

#[database_test]
async fn returns_a_page_of_movies_in_the_users_language(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    preferences::save(
        &support::app_context(&db).await,
        user.id,
        &UserPreferences::new(Locale::FrFr),
    )
    .await
    .unwrap();
    let tmdb = FakeTmdb::start().await;
    let mut page_2 = fixture("search_movie");
    page_2["page"] = json!(2);
    Mock::given(method("GET"))
        .and(path("/search/movie"))
        .and(query_param("query", "adélie"))
        .and(query_param("page", "2"))
        .and(query_param("language", "fr-FR"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page_2))
        .expect(1)
        .mount(&tmdb.server)
        .await;
    let mut browser = Client::with_metadata_providers(&db, tmdb.metadata_providers()).await;
    browser.sign_in(&user).await;

    let response = browser
        .get("/api/search?query=ad%C3%A9lie&content_type=movie&page=2")
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(response.body["next_page"], 3);
    let results = response.body["results"].as_array().unwrap();
    assert_eq!(results.len(), 4);
    assert_eq!(
        results[0],
        json!({
            "content_type": "movie",
            "external_id": "9000001",
            "title": "Adélie",
            "date": "2003-10-08",
            "overview": "On a windswept Breton island, the quiet yet stubborn Adélie Marchand inherits a \
                lighthouse that has been dark for thirty years. Soon Adelie is mending lamps, nets \
                and old quarrels alike. Then a stranger rows ashore in the fog, with a map of an \
                island that nobody else can see.",
            "poster": [
                {"url": "https://image.tmdb.org/t/p/w92/adelie-poster-en.jpg", "width": 92, "height": 138},
                {"url": "https://image.tmdb.org/t/p/w154/adelie-poster-en.jpg", "width": 154, "height": 231},
                {"url": "https://image.tmdb.org/t/p/w185/adelie-poster-en.jpg", "width": 185, "height": 278},
                {"url": "https://image.tmdb.org/t/p/w342/adelie-poster-en.jpg", "width": 342, "height": 513},
                {"url": "https://image.tmdb.org/t/p/w500/adelie-poster-en.jpg", "width": 500, "height": 750},
                {"url": "https://image.tmdb.org/t/p/w780/adelie-poster-en.jpg", "width": 780, "height": 1170},
            ],
            "creators": [],
        })
    );
    assert_eq!(results[2].get("poster"), Some(&json!(null)));
}

#[database_test]
async fn returns_a_page_of_tv_shows(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let tmdb = FakeTmdb::start().await;
    tmdb.answer("/search/tv", fixture("search_tv")).await;
    let mut browser = Client::with_metadata_providers(&db, tmdb.metadata_providers()).await;
    browser.sign_in(&user).await;

    let response = browser
        .get("/api/search?query=adelie&content_type=tv_show")
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(response.body["next_page"], 2);
    let results = response.body["results"].as_array().unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["content_type"], "tv_show");
    assert_eq!(results[0]["external_id"], "9000025");
}

#[database_test]
async fn returns_a_page_of_books(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let hardcover = FakeHardcover::start().await;
    hardcover
        .answer("SearchBooks", fake_hardcover::fixture("search_books"))
        .await;
    let mut browser = Client::with_metadata_providers(&db, hardcover.metadata_providers()).await;
    browser.sign_in(&user).await;

    let response = browser
        .get("/api/search?query=balthazar&content_type=book")
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(response.body["next_page"], 2);
    let results = response.body["results"].as_array().unwrap();
    assert_eq!(results.len(), 5);
    assert_eq!(
        results[2],
        json!({
            "content_type": "book",
            "external_id": "9100003",
            "title": "Balthazar and the Goslings",
            "date": "1974-11-06",
            "overview": "Sept oisons suivent Balthazar jusqu'à la boulangerie, et refusent d'en sortir. \
                à partir de 6 ans.",
            "poster": [{
                "url": "https://assets.hardcover.app/edition/9120003/0000000000000000000000000000000000000003.jpeg",
                "width": 377,
                "height": 500,
            }],
            "creators": ["Rémi Castellane", "Hugo Berthier"],
        })
    );
}

#[database_test]
async fn returns_the_sports_events_on_one_page(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let sportarr = FakeSportarr::start().await;
    sportarr
        .answer(
            "/search/event/toro%25lindholm",
            fake_sportarr::fixture("search_events"),
        )
        .await;
    let mut browser = Client::with_metadata_providers(&db, sportarr.metadata_providers()).await;
    browser.sign_in(&user).await;

    let response = browser
        .get("/api/search?query=toro%20lindholm&content_type=sports_event")
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(response.body["next_page"], json!(null));
    let results = response.body["results"].as_array().unwrap();
    assert_eq!(results.len(), 6);
    assert_eq!(
        results[3],
        json!({
            "content_type": "sports_event",
            "external_id": "ev-9000001",
            "title": "Toro Ávila vs Edgar Lindholm",
            "date": "2024-11-09",
            "overview": null,
            "poster": [{
                "url": "https://sportarr.net/static/images/event/00/00000000-0000-4000-8000-000000000001/poster_thesportsdb_000000000011.jpg?v=g1-000000000011",
                "width": 680,
                "height": 1000,
            }],
            "creators": ["Boxing"],
        })
    );
}

#[database_test]
async fn returns_only_the_librarys_content_without_asking_tmdb_when_asked(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let movie = ContentType::Movie;
    let in_library =
        support::create_content(&db, movie, "9000001", "Adélie", Some("2003-10-08")).await;
    support::add_to_library(&db, in_library).await;
    support::create_content(&db, movie, "9000002", "Adélie Returns", None).await;
    let tmdb = FakeTmdb::start().await;
    let mut browser = Client::with_metadata_providers(&db, tmdb.metadata_providers()).await;
    browser.sign_in(&user).await;

    let response = browser
        .get("/api/search?query=adelie&content_type=movie&in_library=true")
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(
        response.body,
        json!({
            "results": [{
                "content_type": "movie",
                "external_id": "9000001",
                "title": "Adélie",
                "date": "2003-10-08",
                "overview": null,
                "poster": null,
                "creators": [],
            }],
            "next_page": null,
        })
    );
    assert!(tmdb.server.received_requests().await.unwrap().is_empty());
}

#[database_test]
async fn refuses_a_search_without_a_content_type(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser.get("/api/search?query=adelie").await;

    assert_eq!(response.status, StatusCode::BAD_REQUEST);
    assert_eq!(response.body["code"], "invalid_request");
}

#[database_test]
async fn returns_the_first_page_by_default(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let tmdb = FakeTmdb::start().await;
    Mock::given(method("GET"))
        .and(path("/search/movie"))
        .and(query_param("page", "1"))
        .and(query_param("language", "en-US"))
        .respond_with(ResponseTemplate::new(200).set_body_json(fixture("search_movie")))
        .expect(1)
        .mount(&tmdb.server)
        .await;
    let mut browser = Client::with_metadata_providers(&db, tmdb.metadata_providers()).await;
    browser.sign_in(&user).await;

    let response = browser
        .get("/api/search?query=adelie&content_type=movie")
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(response.body["next_page"], 2);
}

#[database_test]
async fn refuses_a_page_below_1(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser
        .get("/api/search?query=adelie&content_type=movie&page=0")
        .await;

    assert_eq!(response.status, StatusCode::BAD_REQUEST);
    assert_eq!(response.body["code"], "invalid_request");
}

#[database_test]
async fn fails_when_tmdb_does(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let tmdb = FakeTmdb::start().await;
    Mock::given(method("GET"))
        .and(path("/search/movie"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&tmdb.server)
        .await;
    let mut browser = Client::with_metadata_providers(&db, tmdb.metadata_providers()).await;
    browser.sign_in(&user).await;

    let response = browser
        .get("/api/search?query=adelie&content_type=movie")
        .await;

    assert_eq!(response.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(response.body["code"], "internal_error");
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let response = Client::new(&db)
        .await
        .get("/api/search?query=adelie&content_type=movie")
        .await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}
