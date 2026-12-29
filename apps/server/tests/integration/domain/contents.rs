mod image;
mod matching;
mod metadata {
    mod hardcover;
    mod sportarr;
    mod tmdb;
}
mod search_in_library;

use std::num::NonZeroU32;

use jiff::{SignedDuration, civil::date};
use serde_json::json;
use sqlx::PgPool;
use watch_club::{
    db::Pool,
    domain::{
        accounts::preferences::Locale,
        contents::{
            self, ContentId, ContentType, ExternalContentId, SearchResults,
            metadata::{HardcoverId, MetadataProviders, SportarrId, TmdbId},
        },
    },
    jobs,
};
use watch_club_test_macros::database_test;
use wiremock::{
    Mock, ResponseTemplate,
    matchers::{method, path, query_param},
};

use crate::support::{
    self, FakeHardcover, FakeSportarr, FakeTmdb, fake_hardcover, fake_sportarr,
    fake_tmdb::{self, fixture},
};

#[tokio::test]
async fn search_finds_movies_on_tmdb_without_the_spaces_around_the_query() {
    let tmdb = FakeTmdb::start().await;
    Mock::given(method("GET"))
        .and(path("/search/movie"))
        .and(query_param("query", "adelie"))
        .and(query_param("language", "fr-FR"))
        .respond_with(ResponseTemplate::new(200).set_body_json(fixture("search_movie")))
        .expect(1)
        .mount(&tmdb.server)
        .await;

    let found = contents::search(
        &tmdb.metadata_providers(),
        " adelie ",
        ContentType::Movie,
        NonZeroU32::MIN,
        Locale::FrFr,
    )
    .await
    .unwrap();

    assert_eq!(found.results.len(), 4);
}

#[tokio::test]
async fn search_finds_tv_shows_on_tmdb() {
    let tmdb = FakeTmdb::start().await;
    Mock::given(method("GET"))
        .and(path("/search/tv"))
        .and(query_param("query", "adelie"))
        .and(query_param("language", "fr-FR"))
        .respond_with(ResponseTemplate::new(200).set_body_json(fixture("search_tv")))
        .expect(1)
        .mount(&tmdb.server)
        .await;

    let found = contents::search(
        &tmdb.metadata_providers(),
        "adelie",
        ContentType::TvShow,
        NonZeroU32::MIN,
        Locale::FrFr,
    )
    .await
    .unwrap();

    assert_eq!(found.results.len(), 1);
}

#[tokio::test]
async fn search_finds_sports_events_on_sportarr() {
    let sportarr = FakeSportarr::start().await;
    sportarr
        .answer(
            "/search/event/toro",
            fake_sportarr::fixture("search_events"),
        )
        .await;

    let found = contents::search(
        &sportarr.metadata_providers(),
        "toro",
        ContentType::SportsEvent,
        NonZeroU32::MIN,
        Locale::FrFr,
    )
    .await
    .unwrap();

    assert_eq!(found.results[0].title, "Toro Ávila vs Milos Ferrand");
}

#[tokio::test]
async fn search_finds_books_on_hardcover() {
    let hardcover = FakeHardcover::start().await;
    hardcover
        .answer("SearchBooks", fake_hardcover::fixture("search_books"))
        .await;

    let found = contents::search(
        &hardcover.metadata_providers(),
        "balthazar",
        ContentType::Book,
        NonZeroU32::MIN,
        Locale::FrFr,
    )
    .await
    .unwrap();

    assert_eq!(found.results[0].title, "Balthazar the Baker");
}

#[tokio::test]
async fn search_matches_nothing_for_a_blank_query_without_asking_tmdb() {
    let tmdb = FakeTmdb::start().await;

    let found = contents::search(
        &tmdb.metadata_providers(),
        "  ",
        ContentType::Movie,
        NonZeroU32::MIN,
        Locale::EnUs,
    )
    .await
    .unwrap();

    assert_eq!(found, SearchResults::default());
    assert!(tmdb.server.received_requests().await.unwrap().is_empty());
}

#[database_test]
async fn get_by_external_id_saves_a_movie_the_first_time_and_reads_it_after(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    Mock::given(method("GET"))
        .and(path("/movie/9000001"))
        .respond_with(ResponseTemplate::new(200).set_body_json(fixture("movie_details")))
        .expect(1)
        .mount(&tmdb.server)
        .await;
    let context = support::app_context_with(&db, tmdb.metadata_providers()).await;

    let first = contents::get_by_external_id(&context, adelie(), Locale::FrFr)
        .await
        .unwrap()
        .unwrap();
    let second = contents::get_by_external_id(&context, adelie(), Locale::FrFr)
        .await
        .unwrap()
        .unwrap();

    assert_eq!(first, second);
    assert_eq!(first.title, "Le Phare d'Adélie Marchand");
    assert_eq!(first.runtime_seconds, Some(104 * 60));
    assert_eq!(first.media_group_count, 0);
    assert_eq!(first.credits.len(), 5);
    assert_eq!(queued_refreshes(&db).await, 0);
}

#[database_test]
async fn get_by_external_id_returns_the_texts_in_the_locale_or_else_in_english(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let context = support::app_context_with(&db, tmdb.metadata_providers()).await;

    let english = contents::get_by_external_id(&context, adelie(), Locale::EnUs)
        .await
        .unwrap()
        .unwrap();
    let french = contents::get_by_external_id(&context, cinder_cove(), Locale::FrFr)
        .await
        .unwrap()
        .unwrap();

    assert_eq!(english.title, "Adélie");
    assert_eq!(
        english.trailer_url.as_deref(),
        Some("https://www.youtube.com/watch?v=example-en1")
    );
    // TMDB has no French title, but a French overview
    assert_eq!(french.title, "Cinder Cove");
    assert!(
        french
            .overview
            .unwrap()
            .starts_with("L'histoire d'une tempête")
    );
    assert_eq!(french.media_group_count, 1);
    assert_eq!(french.runtime_seconds, None);
}

#[database_test]
async fn get_by_external_id_queues_a_refresh_of_a_content_saved_over_a_day_ago(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let context = support::app_context_with(&db, tmdb.metadata_providers()).await;
    let saved = contents::get_by_external_id(&context, adelie(), Locale::EnUs)
        .await
        .unwrap()
        .unwrap();
    make_stale(&db, saved.id).await;

    let content = contents::get_by_external_id(&context, adelie(), Locale::EnUs)
        .await
        .unwrap()
        .unwrap();

    assert_eq!(content, saved);
    assert_eq!(queued_refreshes(&db).await, 1);
}

#[database_test]
async fn get_by_external_id_queues_one_refresh_per_stale_content(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let context = support::app_context_with(&db, tmdb.metadata_providers()).await;
    let view = async |external_content_id| {
        contents::get_by_external_id(&context, external_content_id, Locale::EnUs)
            .await
            .unwrap()
            .unwrap()
    };
    for external_content_id in [adelie(), cinder_cove()] {
        let saved = view(external_content_id).await;
        make_stale(&db, saved.id).await;
    }

    for _ in 0..3 {
        view(adelie()).await;
    }
    assert_eq!(queued_refreshes(&db).await, 1);

    view(cinder_cove()).await;
    assert_eq!(queued_refreshes(&db).await, 2);
}

#[database_test]
async fn get_by_external_id_queues_a_refresh_again_once_the_last_one_ran(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let context = support::app_context_with(&db, tmdb.metadata_providers()).await;
    let view = async || {
        contents::get_by_external_id(&context, adelie(), Locale::EnUs)
            .await
            .unwrap()
            .unwrap()
    };
    let saved = view().await;
    make_stale(&db, saved.id).await;
    view().await;
    jobs::run_due_jobs_until_idle(&context).await.unwrap();
    assert_eq!(queued_refreshes(&db).await, 0);

    make_stale(&db, saved.id).await;
    view().await;

    assert_eq!(queued_refreshes(&db).await, 1);
}

#[database_test]
async fn get_by_external_id_returns_a_saved_content_when_tmdb_is_down(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let saved = contents::get_by_external_id(
        &support::app_context_with(&db, tmdb.metadata_providers()).await,
        adelie(),
        Locale::EnUs,
    )
    .await
    .unwrap()
    .unwrap();
    make_stale(&db, saved.id).await;

    let content =
        contents::get_by_external_id(&support::app_context(&db).await, adelie(), Locale::EnUs)
            .await
            .unwrap()
            .unwrap();

    assert_eq!(content, saved);
}

#[database_test]
async fn get_by_external_id_returns_a_saved_content_when_its_refresh_cant_be_queued(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let context = support::app_context_with(&db, tmdb.metadata_providers()).await;
    let saved = contents::get_by_external_id(&context, adelie(), Locale::EnUs)
        .await
        .unwrap()
        .unwrap();
    make_stale(&db, saved.id).await;
    // Queuing then fails, as the database has no jobs table
    sqlx::raw_sql("DROP TABLE jobs").execute(&db).await.unwrap();

    let content = contents::get_by_external_id(&context, adelie(), Locale::EnUs)
        .await
        .unwrap()
        .unwrap();

    assert_eq!(content, saved);
}

#[database_test]
async fn get_by_external_id_is_none_when_tmdb_has_no_such_content(db: PgPool) {
    let db = watch_club::db::instrument(db);
    // Answers 404 to every request
    let tmdb = FakeTmdb::start().await;

    let content = contents::get_by_external_id(
        &support::app_context_with(&db, tmdb.metadata_providers()).await,
        adelie(),
        Locale::EnUs,
    )
    .await
    .unwrap();

    assert_eq!(content, None);
}

#[database_test]
async fn get_by_external_id_saves_a_sports_event_and_a_book(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let sportarr = FakeSportarr::start().await;
    sportarr
        .answer("/lookup/event/ev-9000001", fake_sportarr::fixture("event"))
        .await;
    let hardcover = FakeHardcover::start().await;
    hardcover
        .answer("Book", fake_hardcover::fixture("book"))
        .await;
    let context = support::app_context_with(
        &db,
        MetadataProviders {
            tmdb: fake_tmdb::unreachable(),
            sportarr: sportarr.client(),
            hardcover: hardcover.client(),
        },
    )
    .await;
    let event_id = ExternalContentId::SportsEvent(SportarrId::new("ev-9000001"));
    let book_id = ExternalContentId::Book(HardcoverId::new(9_100_001));

    let event = contents::get_by_external_id(&context, event_id, Locale::FrFr)
        .await
        .unwrap()
        .unwrap();
    let book = contents::get_by_external_id(&context, book_id, Locale::FrFr)
        .await
        .unwrap()
        .unwrap();

    assert_eq!(event.title, "Toro Ávila vs Edgar Lindholm");
    assert_eq!(event.credits[0].name, "Boxing");
    assert_eq!(book.title, "Balthazar the Baker");
    assert_eq!(book.credits.len(), 2);
}

#[database_test]
async fn list_media_lists_the_episodes_in_order_with_their_texts_in_the_locale(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let tv_show = contents::get_by_external_id(
        &support::app_context_with(&db, tmdb.metadata_providers()).await,
        cinder_cove(),
        Locale::EnUs,
    )
    .await
    .unwrap()
    .unwrap();

    let episodes = contents::list_media(&db, tv_show.id, Locale::FrFr)
        .await
        .unwrap();

    let numbers: Vec<_> = episodes
        .iter()
        .map(|episode| (episode.group_number, episode.number_in_group))
        .collect();
    assert_eq!(
        numbers,
        (1..=5)
            .map(|number| (Some(1), Some(number)))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        episodes[1].title.as_deref(),
        Some("Gardez les lampes allumées")
    );
    assert_eq!(episodes[1].release_date, Some(date(2017, 3, 14)));
    assert_eq!(episodes[1].runtime_seconds, Some(57 * 60));
}

#[database_test]
async fn list_media_titles_an_episode_in_english_when_tmdb_has_no_polish_title(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let tv_show = contents::get_by_external_id(
        &support::app_context_with(&db, tmdb.metadata_providers()).await,
        cinder_cove(),
        Locale::PlPl,
    )
    .await
    .unwrap()
    .unwrap();

    let polish = contents::list_media(&db, tv_show.id, Locale::PlPl)
        .await
        .unwrap();

    let english = contents::list_media(&db, tv_show.id, Locale::EnUs)
        .await
        .unwrap();
    assert_eq!(polish[1].title.as_deref(), Some("Niech płoną lampy"));
    // TMDB calls it "Odcinek 3"
    assert!(polish[2].title.is_some());
    assert_eq!(polish[2].title, english[2].title);
}

#[database_test]
async fn refresh_saves_what_changed_and_deletes_the_episodes_tmdb_no_longer_lists(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let tv_show = contents::get_by_external_id(
        &support::app_context_with(&db, tmdb.metadata_providers()).await,
        cinder_cove(),
        Locale::EnUs,
    )
    .await
    .unwrap()
    .unwrap();
    make_stale(&db, tv_show.id).await;
    let mut details = fixture("tv_details");
    details["name"] = json!("La Crique des Cendres");
    details["translations"]["translations"] = json!([]);
    details["original_name"] = json!("La Crique des Cendres");
    details["season/1"]["episodes"]
        .as_array_mut()
        .unwrap()
        .truncate(3);
    let [french, polish] = ["tv_seasons_fr", "tv_seasons_pl"].map(|name| {
        let mut seasons = fixture(name);
        seasons["season/1"]["episodes"]
            .as_array_mut()
            .unwrap()
            .truncate(3);
        seasons
    });
    let refreshed_tmdb = FakeTmdb::start().await;
    refreshed_tmdb
        .answer_in("/tv/9000002", Locale::EnUs, details)
        .await;
    refreshed_tmdb
        .answer_in("/tv/9000002", Locale::FrFr, french)
        .await;
    refreshed_tmdb
        .answer_in("/tv/9000002", Locale::PlPl, polish)
        .await;
    let context = support::app_context_with(&db, refreshed_tmdb.metadata_providers()).await;
    contents::get_by_external_id(&context, cinder_cove(), Locale::EnUs)
        .await
        .unwrap()
        .unwrap();

    jobs::run_due_jobs_until_idle(&context).await.unwrap();

    let content = contents::get_by_external_id(&context, cinder_cove(), Locale::EnUs)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(content.id, tv_show.id);
    assert_eq!(content.title, "La Crique des Cendres");
    let episodes = contents::list_media(&db, tv_show.id, Locale::EnUs)
        .await
        .unwrap();
    assert_eq!(episodes.len(), 3);
    assert_eq!(queued_refreshes(&db).await, 0);
}

#[database_test]
async fn refresh_keeps_a_content_tmdb_no_longer_knows(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let saved = contents::get_by_external_id(
        &support::app_context_with(&db, tmdb.metadata_providers()).await,
        adelie(),
        Locale::EnUs,
    )
    .await
    .unwrap()
    .unwrap();
    // Answers 404 to every request
    let empty_tmdb = FakeTmdb::start().await;

    let empty_context = support::app_context_with(&db, empty_tmdb.metadata_providers()).await;

    contents::refresh_from_metadata_provider(&empty_context, saved.id)
        .await
        .unwrap();

    let content = contents::get_by_external_id(&empty_context, adelie(), Locale::EnUs)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(content, saved);
}

#[database_test]
async fn save_if_stale_saves_a_content_nobody_opened_yet(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;

    let content_id = contents::save_if_stale(
        &support::app_context_with(&db, tmdb.metadata_providers()).await,
        &adelie(),
        SignedDuration::from_mins(15),
    )
    .await
    .unwrap();

    let saved =
        contents::get_by_external_id(&support::app_context(&db).await, adelie(), Locale::EnUs)
            .await
            .unwrap()
            .unwrap();
    assert_eq!(content_id, Some(saved.id));
}

#[database_test]
async fn save_if_stale_leaves_a_content_saved_in_the_last_max_age_alone(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let max_age = SignedDuration::from_mins(15);
    let saved = contents::save_if_stale(
        &support::app_context_with(&db, tmdb.metadata_providers()).await,
        &adelie(),
        max_age,
    )
    .await
    .unwrap();

    // TMDB isn't called again: nothing answers these Metadata Providers
    let content_id = contents::save_if_stale(&support::app_context(&db).await, &adelie(), max_age)
        .await
        .unwrap();

    assert_eq!(content_id, saved);
}

#[database_test]
async fn save_if_stale_saves_a_content_saved_over_max_age_ago_again(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let context = support::app_context_with(&db, tmdb.metadata_providers()).await;
    let max_age = SignedDuration::from_mins(15);
    let saved = contents::save_if_stale(&context, &adelie(), max_age)
        .await
        .unwrap()
        .unwrap();
    make_stale(&db, saved).await;

    let content_id = contents::save_if_stale(&context, &adelie(), max_age)
        .await
        .unwrap();

    assert_eq!(content_id, Some(saved));
    assert!(refreshed_recently(&db, saved).await);
}

#[database_test]
async fn save_if_stale_is_none_when_its_metadata_provider_doesnt_know_it(db: PgPool) {
    let db = watch_club::db::instrument(db);
    // Answers 404 to every request
    let tmdb = FakeTmdb::start().await;

    let content_id = contents::save_if_stale(
        &support::app_context_with(&db, tmdb.metadata_providers()).await,
        &adelie(),
        SignedDuration::from_mins(15),
    )
    .await
    .unwrap();

    assert_eq!(content_id, None);
}

/// Returns the External ID of the Movie of `fixtures/tmdb`, Adélie.
fn adelie() -> ExternalContentId {
    ExternalContentId::Movie(TmdbId::new(fake_tmdb::MOVIE_ID))
}

/// Returns the External ID of the TV Show of `fixtures/tmdb`, Cinder Cove.
fn cinder_cove() -> ExternalContentId {
    ExternalContentId::TvShow(TmdbId::new(fake_tmdb::TV_SHOW_ID))
}

/// Marks the Content as saved two days ago.
async fn make_stale(db: &Pool, content_id: ContentId) {
    sqlx::query!(
        "UPDATE contents SET metadata_refreshed_at = now() - interval '2 days' WHERE id = $1",
        content_id as ContentId,
    )
    .execute(db)
    .await
    .unwrap();
}

/// Returns whether the Content was saved from its Metadata Provider in the last minute.
async fn refreshed_recently(db: &Pool, content_id: ContentId) -> bool {
    sqlx::query_scalar!(
        r#"
        SELECT metadata_refreshed_at > now() - interval '1 minute' AS "recently!"
        FROM contents
        WHERE id = $1
        "#,
        content_id as ContentId,
    )
    .fetch_one(db)
    .await
    .unwrap()
}

/// Returns the number of refreshes of a Content waiting in the queue.
async fn queued_refreshes(db: &Pool) -> i64 {
    sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "count!" FROM jobs
        WHERE kind = 'refresh_content' AND state = 'available'
        "#
    )
    .fetch_one(db)
    .await
    .unwrap()
}

#[test]
fn external_content_id_reads_the_tmdb_id_of_a_movie_or_a_tv_show() {
    assert_eq!(
        ExternalContentId::parse(ContentType::Movie, "9000001"),
        Some(ExternalContentId::Movie(TmdbId::new(9_000_001)))
    );
    assert_eq!(
        ExternalContentId::parse(ContentType::TvShow, "9000004"),
        Some(ExternalContentId::TvShow(TmdbId::new(9_000_004)))
    );
}

#[test]
fn external_content_id_reads_the_hardcover_id_of_a_book() {
    assert_eq!(
        ExternalContentId::parse(ContentType::Book, "9100001"),
        Some(ExternalContentId::Book(HardcoverId::new(9_100_001)))
    );
    for text in ["balthazar", "2147483648"] {
        assert_eq!(
            ExternalContentId::parse(ContentType::Book, text),
            None,
            "{text}"
        );
    }
}

#[test]
fn external_content_id_reads_the_sportarr_id_of_a_sports_event() {
    assert_eq!(
        ExternalContentId::parse(ContentType::SportsEvent, "ev-0900001"),
        Some(ExternalContentId::SportsEvent(SportarrId::new(
            "ev-0900001"
        )))
    );
}

#[test]
fn external_content_id_reads_nothing_from_text_that_cant_be_a_tmdb_id() {
    for text in ["", "adelie", "-1", "1.5", "4294967296"] {
        assert_eq!(
            ExternalContentId::parse(ContentType::Movie, text),
            None,
            "{text}"
        );
    }
}

#[test]
fn external_content_id_gives_its_type_and_external_id() {
    let external_content_id = ExternalContentId::TvShow(TmdbId::new(9_000_004));

    assert_eq!(
        (
            external_content_id.content_type(),
            external_content_id.external_id()
        ),
        (ContentType::TvShow, "9000004".to_owned())
    );
}
