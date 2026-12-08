//! Matching a file to the Media it holds at TMDB, through `contents::matching`: each step that
//! finds its Movie or its TV Show, the TV Show Episodes it holds, and what it saves.

use serde_json::json;
use sqlx::PgPool;
use watch_club::{
    db::Pool,
    domain::contents::{
        MediaId,
        matching::{
            self, EpisodeIdentity, MatchedPart, MediaIdentity, MovieIdentity,
            TvShowEpisodesIdentity, TvShowIdentity,
        },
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

/// The TVDB and IMDb IDs of the TV Show of `fixtures/tmdb`, Chernobyl
const TV_SHOW_TVDB_ID: u32 = 360_893;
const TV_SHOW_IMDB_ID: &str = "tt7366338";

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

/// Returns the ID of the saved TV Show Episode with this number, in season 1 of the TV Show with
/// this TMDB ID.
async fn media_id_of_episode(db: &Pool, tmdb_id: u32, episode_number: i32) -> MediaId {
    sqlx::query_scalar!(
        r#"
        SELECT m.id
        FROM media m
        JOIN contents c ON c.id = m.content_id
        WHERE c.content_type = 'tv_show' AND c.main_external_id = $1
            AND m.group_number = 1 AND m.number_in_group = $2
        "#,
        tmdb_id.to_string(),
        episode_number,
    )
    .fetch_one(db)
    .await
    .unwrap()
}

/// Matches a file with this identity to its Movie at the TMDB, and returns the Parts it holds.
async fn match_movie(db: &Pool, tmdb: &FakeTmdb, identity: MovieIdentity) -> Vec<MatchedPart> {
    matching::match_media(
        db,
        &tmdb.metadata_providers(),
        &MediaIdentity::Movie(identity),
    )
    .await
    .unwrap()
}

/// Returns the first Part of the Media.
const fn first_part(media_id: MediaId) -> MatchedPart {
    MatchedPart {
        media_id,
        number: 1,
    }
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
            "total_pages": 1,
            "total_results": results.len(),
            "results": results,
        })))
        .mount(&tmdb.server)
        .await;
}

#[database_test]
async fn match_media_finds_the_movie_with_the_files_tmdb_id(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let identity = MovieIdentity {
        tmdb_id: Some(TmdbId::new(fake_tmdb::MOVIE_ID)),
        ..MovieIdentity::default()
    };

    let parts = match_movie(&db, &tmdb, identity).await;

    assert_eq!(
        parts,
        [first_part(
            media_id_of_movie(&db, fake_tmdb::MOVIE_ID).await
        )]
    );
}

#[database_test]
async fn match_media_finds_the_movie_with_the_files_imdb_id(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    answer_find_by_imdb_id(&tmdb, IMDB_ID, Some(fake_tmdb::MOVIE_ID)).await;
    let identity = MovieIdentity {
        imdb_id: Some(IMDB_ID.to_owned()),
        ..MovieIdentity::default()
    };

    let parts = match_movie(&db, &tmdb, identity).await;

    assert_eq!(
        parts,
        [first_part(
            media_id_of_movie(&db, fake_tmdb::MOVIE_ID).await
        )]
    );
}

#[database_test]
async fn match_media_finds_the_movie_with_the_files_title_and_year(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    answer_search_by_title(&tmdb, "Amélie", Some(fake_tmdb::MOVIE_ID)).await;
    let identity = MovieIdentity {
        title: Some("Amélie".to_owned()),
        year: Some(2001),
        ..MovieIdentity::default()
    };

    let parts = match_movie(&db, &tmdb, identity).await;

    assert_eq!(
        parts,
        [first_part(
            media_id_of_movie(&db, fake_tmdb::MOVIE_ID).await
        )]
    );
}

#[database_test]
async fn match_media_goes_on_to_the_next_step_when_tmdb_doesnt_know_an_id(db: PgPool) {
    let db = watch_club::db::instrument(db);
    // TMDB knows no Movie 1, such as a duplicate it deleted, and finds Amélie by its IMDb ID
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    answer_find_by_imdb_id(&tmdb, IMDB_ID, Some(fake_tmdb::MOVIE_ID)).await;
    let identity = MovieIdentity {
        tmdb_id: Some(TmdbId::new(1)),
        imdb_id: Some(IMDB_ID.to_owned()),
        ..MovieIdentity::default()
    };

    let parts = match_movie(&db, &tmdb, identity).await;

    assert_eq!(
        parts,
        [first_part(
            media_id_of_movie(&db, fake_tmdb::MOVIE_ID).await
        )]
    );
}

#[database_test]
async fn match_media_finds_no_part_when_no_step_finds_the_movie(db: PgPool) {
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

    let parts = match_movie(&db, &tmdb, identity).await;

    assert_eq!(parts, []);
}

#[database_test]
async fn match_media_asks_tmdb_nothing_when_the_file_says_nothing_of_its_movie(db: PgPool) {
    let db = watch_club::db::instrument(db);

    let parts = matching::match_media(
        &db,
        &crate::support::unreachable_metadata_providers(),
        &MediaIdentity::Movie(MovieIdentity::default()),
    )
    .await
    .unwrap();

    assert_eq!(parts, []);
}

/// Matches a file of the TV Show with this identity, which holds these episodes of season 1, at
/// the TMDB, and returns the Parts it holds.
async fn match_episodes(
    db: &Pool,
    tmdb: &FakeTmdb,
    tv_show: TvShowIdentity,
    episodes: &[(i32, &str)],
) -> Vec<MatchedPart> {
    let episodes = episodes
        .iter()
        .map(|&(episode_number, title)| EpisodeIdentity {
            season_number: 1,
            episode_number,
            title: Some(title.to_owned()),
            air_date: None,
        })
        .collect();
    let identity = MediaIdentity::TvShowEpisodes(TvShowEpisodesIdentity { tv_show, episodes });

    matching::match_media(db, &tmdb.metadata_providers(), &identity)
        .await
        .unwrap()
}

/// Answers TMDB's search for a TV Show with this ID from another catalog, `tvdb_id` or `imdb_id`,
/// with the TMDB ID.
async fn answer_find_tv_show(tmdb: &FakeTmdb, external_id: &str, source: &str, found: u32) {
    Mock::given(method("GET"))
        .and(path(format!("/find/{external_id}")))
        .and(query_param("external_source", source))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "movie_results": [],
            "person_results": [],
            "tv_results": [{"id": found}],
        })))
        .mount(&tmdb.server)
        .await;
}

#[database_test]
async fn match_media_finds_the_tv_show_episodes_with_the_tv_shows_tmdb_id(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let tv_show = TvShowIdentity {
        tmdb_id: Some(TmdbId::new(fake_tmdb::TV_SHOW_ID)),
        ..TvShowIdentity::default()
    };

    let parts = match_episodes(
        &db,
        &tmdb,
        tv_show,
        &[(2, "Please Remain Calm"), (3, "Open Wide, O Earth")],
    )
    .await;

    assert_eq!(
        parts,
        [
            first_part(media_id_of_episode(&db, fake_tmdb::TV_SHOW_ID, 2).await),
            first_part(media_id_of_episode(&db, fake_tmdb::TV_SHOW_ID, 3).await),
        ]
    );
}

#[database_test]
async fn match_media_finds_the_tv_show_with_its_tvdb_id_else_its_imdb_id(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    answer_find_tv_show(
        &tmdb,
        &TV_SHOW_TVDB_ID.to_string(),
        "tvdb_id",
        fake_tmdb::TV_SHOW_ID,
    )
    .await;
    answer_find_tv_show(&tmdb, TV_SHOW_IMDB_ID, "imdb_id", fake_tmdb::TV_SHOW_ID).await;
    let by_tvdb_id = TvShowIdentity {
        tvdb_id: Some(TV_SHOW_TVDB_ID),
        ..TvShowIdentity::default()
    };
    let by_imdb_id = TvShowIdentity {
        imdb_id: Some(TV_SHOW_IMDB_ID.to_owned()),
        ..TvShowIdentity::default()
    };

    for tv_show in [by_tvdb_id, by_imdb_id] {
        let parts = match_episodes(&db, &tmdb, tv_show, &[(1, "1:23:45")]).await;

        assert_eq!(
            parts,
            [first_part(
                media_id_of_episode(&db, fake_tmdb::TV_SHOW_ID, 1).await
            )]
        );
    }
}

#[database_test]
async fn match_media_finds_the_tv_show_with_its_title_and_year(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    Mock::given(method("GET"))
        .and(path("/search/tv"))
        .and(query_param("query", "Chernobyl"))
        .and(query_param("first_air_date_year", "2019"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "page": 1,
            "total_pages": 1,
            "total_results": 1,
            "results": [{"id": fake_tmdb::TV_SHOW_ID}],
        })))
        .mount(&tmdb.server)
        .await;
    let tv_show = TvShowIdentity {
        title: Some("Chernobyl".to_owned()),
        year: Some(2019),
        ..TvShowIdentity::default()
    };

    let parts = match_episodes(&db, &tmdb, tv_show, &[(5, "Vichnaya Pamyat")]).await;

    assert_eq!(
        parts,
        [first_part(
            media_id_of_episode(&db, fake_tmdb::TV_SHOW_ID, 5).await
        )]
    );
}

#[database_test]
async fn match_media_finds_no_part_when_one_episode_isnt_the_tv_shows(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let tv_show = TvShowIdentity {
        tmdb_id: Some(TmdbId::new(fake_tmdb::TV_SHOW_ID)),
        ..TvShowIdentity::default()
    };

    // Chernobyl has 5 TV Show Episodes
    let parts = match_episodes(
        &db,
        &tmdb,
        tv_show,
        &[(5, "Vichnaya Pamyat"), (6, "Behind the Scenes")],
    )
    .await;

    assert_eq!(parts, []);
}

#[database_test]
async fn match_media_asks_tmdb_nothing_when_the_file_names_no_episode(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let identity = MediaIdentity::TvShowEpisodes(TvShowEpisodesIdentity {
        tv_show: TvShowIdentity {
            tmdb_id: Some(TmdbId::new(fake_tmdb::TV_SHOW_ID)),
            ..TvShowIdentity::default()
        },
        episodes: Vec::new(),
    });

    let parts = matching::match_media(
        &db,
        &crate::support::unreachable_metadata_providers(),
        &identity,
    )
    .await
    .unwrap();

    assert_eq!(parts, []);
}
