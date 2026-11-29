//! Matching a file to its Movie at TMDB, through `contents::matching`: each step, and what it
//! saves.

use serde_json::json;
use sqlx::PgPool;
use watch_club::{
    db::Pool,
    domain::contents::{
        MediaId,
        matching::{self, MovieIdentity},
        metadata::TmdbId,
    },
};
use watch_club_test_macros::database_test;
use wiremock::{
    Mock, ResponseTemplate,
    matchers::{method, path, query_param},
};

use crate::support::{FakeTmdb, fake_tmdb};

/// The IMDb ID of the Movie of `fixtures/tmdb`, Amélie
const IMDB_ID: &str = "tt0211915";

/// Returns the identity of a file that says nothing of its Movie.
fn nothing() -> MovieIdentity {
    MovieIdentity::default()
}

/// Returns the ID of the one Media of the saved Movie with this TMDB ID.
async fn media_id_of_movie(db: &Pool, tmdb_id: u32) -> MediaId {
    sqlx::query_scalar!(
        r#"
        SELECT m.id
        FROM media m
        JOIN contents c ON c.id = m.content_id
        WHERE c.content_type = 'movie' AND c.main_external_id = $1
        "#,
        tmdb_id.to_string(),
    )
    .fetch_one(db)
    .await
    .unwrap()
}

/// Answers TMDB's search for a Movie with this IMDb ID with the TMDB ID, or with no Movie when
/// there's none.
async fn answer_find_by_imdb_id(tmdb: &FakeTmdb, imdb_id: &str, found: Option<u32>) {
    let results: Vec<_> = found.map(|id| json!({"id": id})).into_iter().collect();
    Mock::given(method("GET"))
        .and(path(format!("/find/{imdb_id}")))
        .and(query_param("external_source", "imdb_id"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "movie_results": results,
            "person_results": [],
            "tv_results": [],
        })))
        .mount(&tmdb.server)
        .await;
}

/// Answers TMDB's search for a Movie by title with the TMDB ID, or with no Movie when there's
/// none.
async fn answer_search_by_title(tmdb: &FakeTmdb, title: &str, found: Option<u32>) {
    let results: Vec<_> = found.map(|id| json!({"id": id})).into_iter().collect();
    Mock::given(method("GET"))
        .and(path("/search/movie"))
        .and(query_param("query", title))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "page": 1,
            "results": results,
            "total_pages": 1,
            "total_results": results_count(found),
        })))
        .mount(&tmdb.server)
        .await;
}

/// Returns the number of results an answer of TMDB says it has.
fn results_count(found: Option<u32>) -> u32 {
    u32::from(found.is_some())
}

#[database_test]
async fn match_movie_finds_the_movie_with_the_files_tmdb_id(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let identity = MovieIdentity {
        tmdb_id: Some(TmdbId::new(fake_tmdb::MOVIE_ID)),
        ..nothing()
    };

    let media_id = matching::match_movie(&db, &tmdb.metadata_providers(), &identity)
        .await
        .unwrap();

    assert_eq!(
        media_id,
        Some(media_id_of_movie(&db, fake_tmdb::MOVIE_ID).await)
    );
}

#[database_test]
async fn match_movie_finds_the_movie_with_the_files_imdb_id(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    answer_find_by_imdb_id(&tmdb, IMDB_ID, Some(fake_tmdb::MOVIE_ID)).await;
    let identity = MovieIdentity {
        imdb_id: Some(IMDB_ID.to_owned()),
        ..nothing()
    };

    let media_id = matching::match_movie(&db, &tmdb.metadata_providers(), &identity)
        .await
        .unwrap();

    assert_eq!(
        media_id,
        Some(media_id_of_movie(&db, fake_tmdb::MOVIE_ID).await)
    );
}

#[database_test]
async fn match_movie_finds_the_movie_with_the_files_title_and_year(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    answer_search_by_title(&tmdb, "Amélie", Some(fake_tmdb::MOVIE_ID)).await;
    let identity = MovieIdentity {
        title: Some("Amélie".to_owned()),
        year: Some(2001),
        ..nothing()
    };

    let media_id = matching::match_movie(&db, &tmdb.metadata_providers(), &identity)
        .await
        .unwrap();

    assert_eq!(
        media_id,
        Some(media_id_of_movie(&db, fake_tmdb::MOVIE_ID).await)
    );
}

#[database_test]
async fn match_movie_goes_on_to_the_next_step_when_tmdb_doesnt_know_an_id(db: PgPool) {
    let db = watch_club::db::instrument(db);
    // TMDB knows no Movie 1, such as a duplicate it deleted, and finds Amélie by its IMDb ID
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    answer_find_by_imdb_id(&tmdb, IMDB_ID, Some(fake_tmdb::MOVIE_ID)).await;
    let identity = MovieIdentity {
        tmdb_id: Some(TmdbId::new(1)),
        imdb_id: Some(IMDB_ID.to_owned()),
        ..nothing()
    };

    let media_id = matching::match_movie(&db, &tmdb.metadata_providers(), &identity)
        .await
        .unwrap();

    assert_eq!(
        media_id,
        Some(media_id_of_movie(&db, fake_tmdb::MOVIE_ID).await)
    );
}

#[database_test]
async fn match_movie_is_none_when_no_step_finds_the_movie(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    answer_find_by_imdb_id(&tmdb, IMDB_ID, None).await;
    answer_search_by_title(&tmdb, "Amélie", None).await;
    let identity = MovieIdentity {
        tmdb_id: Some(TmdbId::new(1)),
        imdb_id: Some(IMDB_ID.to_owned()),
        title: Some("Amélie".to_owned()),
        year: Some(2001),
    };

    let media_id = matching::match_movie(&db, &tmdb.metadata_providers(), &identity)
        .await
        .unwrap();

    assert_eq!(media_id, None);
}

#[database_test]
async fn match_movie_asks_tmdb_nothing_when_the_file_says_nothing_of_its_movie(db: PgPool) {
    let db = watch_club::db::instrument(db);

    let media_id = matching::match_movie(
        &db,
        &crate::support::unreachable_metadata_providers(),
        &nothing(),
    )
    .await
    .unwrap();

    assert_eq!(media_id, None);
}
