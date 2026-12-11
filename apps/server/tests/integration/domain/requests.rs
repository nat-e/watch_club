//! Content Requests, through `domain::requests`: requesting a Content and what its page offers, My
//! Requests, and the jobs that submit Content Requests to Radarr, Sonarr and Chaptarr and bring them
//! up to date.

use std::fs;

use futures_util::StreamExt as _;
use sqlx::PgPool;
use tempfile::TempDir;
use watch_club::{
    changes::Change,
    db::Pool,
    domain::{
        accounts::{preferences::Locale, users::CurrentUser},
        contents::{ContentId, ContentType, MediaId, MediaType, metadata::MetadataProviders},
        requests::{
            self, Availability, ContentRequestStatus, EpisodeCounts, MyRequests,
            RequestContentError,
        },
        sources::{self, SourceId},
    },
    jobs,
};
use watch_club_test_macros::database_test;

use crate::support::{
    self, FakeHardcover, FakeServarr, FakeTmdb, fake_hardcover,
    fake_servarr::{self, looked_up_book, queue_entry},
    videos,
};

/// Amélie's TMDB ID
const TMDB_ID: u32 = 194;

/// Radarr's ID of Amélie
const MOVIE_ID: i32 = 7;

/// Saves Amélie, a Movie that isn't in the Library, and returns its ID.
async fn create_amelie(db: &Pool) -> ContentId {
    support::create_content(
        db,
        ContentType::Movie,
        &TMDB_ID.to_string(),
        "Amélie",
        Some("2001-04-25"),
    )
    .await
}

/// Frankenstein's Hardcover ID
const HARDCOVER_ID: i32 = 28722;

/// Saves Frankenstein, a Book that isn't in the Library, and returns its ID.
async fn create_frankenstein(db: &Pool) -> ContentId {
    support::create_content(
        db,
        ContentType::Book,
        &HARDCOVER_ID.to_string(),
        "Frankenstein",
        Some("1818-01-01"),
    )
    .await
}

/// Chernobyl's TMDB ID
const CHERNOBYL_TMDB_ID: u32 = 87108;

/// Sonarr's ID of Chernobyl
const SERIES_ID: i32 = 3;

/// Saves Chernobyl, a TV Show that isn't in the Library, and returns its ID.
async fn create_chernobyl(db: &Pool) -> ContentId {
    support::create_content(
        db,
        ContentType::TvShow,
        &CHERNOBYL_TMDB_ID.to_string(),
        "Chernobyl",
        Some("2019-05-06"),
    )
    .await
}

/// Saves a Sports Event that isn't in the Library, and returns its ID.
async fn create_sports_event(db: &Pool) -> ContentId {
    support::create_content(
        db,
        ContentType::SportsEvent,
        "4be5a0e0-ufc-309",
        "UFC 309",
        None,
    )
    .await
}

/// Returns what the Content's Play or Request button offers the User.
async fn availability(db: &Pool, user: &CurrentUser, content_id: ContentId) -> Availability {
    let mut availabilities = requests::availability_by_content(db, user.id, &[content_id])
        .await
        .unwrap();
    availabilities.remove(&content_id).unwrap()
}

/// Returns what the Content's page shows the User who follows its Content Request.
async fn status(db: &Pool, user: &CurrentUser, content_id: ContentId) -> ContentRequestStatus {
    match availability(db, user, content_id).await {
        Availability::Requested { status } => status,
        other => panic!("the User doesn't follow the Content Request: {other:?}"),
    }
}

async fn request(db: &Pool, user: &CurrentUser, content_id: ContentId) {
    requests::request_content(&support::app_context(db).await, user.id, content_id)
        .await
        .unwrap();
}

async fn run_jobs(db: &Pool) {
    jobs::run_due_jobs_until_idle(&support::app_context(db).await)
        .await
        .unwrap();
}

async fn sync_with_sources(db: &Pool) {
    sync_with_sources_using(db, &support::unreachable_metadata_providers()).await;
}

/// Brings the Content Requests up to date, finding the Content of the files it brings in at these
/// Metadata Providers.
async fn sync_with_sources_using(db: &Pool, metadata_providers: &MetadataProviders) {
    requests::sync_content_requests_with_sources(
        &support::app_context_with(db, metadata_providers.clone()).await,
    )
    .await
    .unwrap();
}

/// Returns the states and attempts of the jobs that submit Content Requests.
async fn submit_jobs(db: &Pool) -> Vec<(String, i16)> {
    sqlx::query!(
        r#"
        SELECT state::text AS "state!", attempt
        FROM jobs
        WHERE kind = 'submit_content_request'
        ORDER BY inserted_at
        "#
    )
    .fetch_all(db)
    .await
    .unwrap()
    .into_iter()
    .map(|job| (job.state, job.attempt))
    .collect()
}

/// Returns the Sources with a Source Request for the Content, with Radarr's ID of it.
async fn source_requests(db: &Pool, content_id: ContentId) -> Vec<(SourceId, i32)> {
    sqlx::query!(
        r#"
        SELECT source_id, item_id AS "item_id: i32"
        FROM source_requests
        WHERE content_id = $1
        ORDER BY source_id
        "#,
        content_id as ContentId,
    )
    .fetch_all(db)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.source_id, row.item_id))
    .collect()
}

/// Requests Amélie for the User, and has a Radarr Source add it, which it returns, with the
/// Movie's ID.
async fn request_amelie_from_radarr(db: &Pool, user: &CurrentUser) -> (ContentId, FakeServarr) {
    let radarr = FakeServarr::radarr().await;
    support::create_app_source(db, &radarr).await;
    radarr.answer_movie_lookup(TMDB_ID, None).await;
    radarr.accept_new_movies(MOVIE_ID).await;
    radarr.accept_commands().await;
    let content_id = create_amelie(db).await;
    request(db, user, content_id).await;
    run_jobs(db).await;
    (content_id, radarr)
}

mod availability_by_content {
    use super::*;

    #[database_test]
    async fn is_requestable_for_a_movie_nobody_requested(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let content_id = create_amelie(&db).await;

        assert_eq!(
            availability(&db, &user, content_id).await,
            Availability::Requestable
        );
    }

    #[database_test]
    async fn is_requestable_for_a_movie_somebody_else_requested(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let requester = support::create_user(&db, "remy").await;
        let user = support::create_user(&db, "colette").await;
        let content_id = create_amelie(&db).await;
        request(&db, &requester, content_id).await;

        assert_eq!(
            availability(&db, &user, content_id).await,
            Availability::Requestable
        );
    }

    #[database_test]
    async fn is_the_status_of_the_content_request_the_user_follows(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let content_id = create_amelie(&db).await;
        request(&db, &user, content_id).await;

        assert_eq!(
            status(&db, &user, content_id).await,
            ContentRequestStatus::Searching
        );
    }

    #[database_test]
    async fn is_in_the_library_once_the_movie_has_a_media_file(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let content_id = create_amelie(&db).await;
        request(&db, &user, content_id).await;
        let media_id = support::add_to_library(&db, content_id).await;

        assert_eq!(
            availability(&db, &user, content_id).await,
            Availability::InLibrary { media_id }
        );
    }

    #[database_test]
    async fn is_requestable_for_a_book_that_isnt_in_the_library(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let content_id = create_frankenstein(&db).await;

        assert_eq!(
            availability(&db, &user, content_id).await,
            Availability::Requestable
        );
    }

    #[database_test]
    async fn reads_what_several_contents_offer_at_once(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let requested_id = create_amelie(&db).await;
        let in_library_id = create_frankenstein(&db).await;
        let media_id = support::add_to_library(&db, in_library_id).await;
        let requestable_id =
            support::create_content(&db, ContentType::Movie, "68", "Brazil", None).await;
        request(&db, &user, requested_id).await;

        let availabilities = requests::availability_by_content(
            &db,
            user.id,
            &[requested_id, in_library_id, requestable_id],
        )
        .await
        .unwrap();

        assert_eq!(availabilities.len(), 3);
        assert_eq!(
            availabilities[&requested_id],
            Availability::Requested {
                status: ContentRequestStatus::Searching,
            }
        );
        assert_eq!(
            availabilities[&in_library_id],
            Availability::InLibrary { media_id }
        );
        assert_eq!(availabilities[&requestable_id], Availability::Requestable);
    }

    #[database_test]
    async fn plays_a_tv_shows_first_episode_in_the_library(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let content_id = create_chernobyl(&db).await;
        // A special, which plays after the seasons, and two Episodes, the second one alone in the
        // Library
        let episodes = support::add_episodes(
            &db,
            content_id,
            &[
                (0, 1, "The Making Of"),
                (1, 1, "1:23:45"),
                (1, 2, "Please Remain Calm"),
            ],
        )
        .await;
        let source_id = support::create_filesystem_source(&db, MediaType::TvShowEpisode).await;
        let media_file_id = support::create_media_file(&db, source_id, "s01e02.mkv").await;
        support::hold_part(&db, media_file_id, episodes[2], 1).await;

        assert_eq!(
            availability(&db, &user, content_id).await,
            Availability::InLibrary {
                media_id: episodes[2]
            }
        );
    }

    #[database_test]
    async fn is_requestable_for_a_tv_show_that_isnt_in_the_library(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let content_id = create_chernobyl(&db).await;

        assert_eq!(
            availability(&db, &user, content_id).await,
            Availability::Requestable
        );
    }

    #[database_test]
    async fn is_unrequestable_for_a_sports_event(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let content_id = create_sports_event(&db).await;

        assert_eq!(
            availability(&db, &user, content_id).await,
            Availability::Unrequestable
        );
    }
}

mod request_content {
    use super::*;

    #[database_test]
    async fn creates_the_content_request_and_queues_its_submission(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let content_id = create_amelie(&db).await;

        request(&db, &user, content_id).await;

        let requested_by = sqlx::query_scalar!(
            "SELECT requested_by_id FROM content_requests WHERE content_id = $1",
            content_id as ContentId,
        )
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!(requested_by, Some(user.id));
        assert_eq!(submit_jobs(&db).await, [("available".to_owned(), 0)]);
    }

    #[database_test]
    async fn gets_another_user_notified_without_submitting_again(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let requester = support::create_user(&db, "remy").await;
        let user = support::create_user(&db, "colette").await;
        let content_id = create_amelie(&db).await;
        request(&db, &requester, content_id).await;

        request(&db, &user, content_id).await;
        request(&db, &user, content_id).await;

        assert_eq!(
            status(&db, &user, content_id).await,
            ContentRequestStatus::Searching
        );
        assert_eq!(submit_jobs(&db).await.len(), 1);
    }

    #[database_test]
    async fn is_unseen_until_the_user_opens_my_requests(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let requester = support::create_user(&db, "remy").await;
        let user = support::create_user(&db, "colette").await;
        let content_id = create_amelie(&db).await;
        request(&db, &requester, content_id).await;

        request(&db, &user, content_id).await;
        let before = requests::count_unseen(&db, user.id).await.unwrap();
        requests::mark_content_requests_seen(&support::app_context(&db).await, user.id)
            .await
            .unwrap();
        let after = requests::count_unseen(&db, user.id).await.unwrap();

        assert_eq!((before, after), (1, 0));
        assert_eq!(requests::count_unseen(&db, requester.id).await.unwrap(), 1);
    }

    #[database_test]
    async fn tells_the_users_apps_what_the_content_offers_now(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let context = support::app_context(&db).await;
        let user = support::create_user(&db, "remy").await;
        let content_id = create_amelie(&db).await;
        let mut changes = Box::pin(context.changes.subscribe(&user));

        requests::request_content(&context, user.id, content_id)
            .await
            .unwrap();
        requests::stop_getting_notified(&context, user.id, content_id)
            .await
            .unwrap();

        // Requesting, then stopping, changes what their Play or Request button offers
        let change = Change::Availability { content_id };
        assert_eq!(changes.next().await, Some(change));
        assert_eq!(changes.next().await, Some(change));
    }

    #[database_test]
    async fn refuses_a_movie_in_the_library_and_a_sports_event(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let movie_id = create_amelie(&db).await;
        support::add_to_library(&db, movie_id).await;
        let sports_event_id = create_sports_event(&db).await;

        for content_id in [movie_id, sports_event_id] {
            let result =
                requests::request_content(&support::app_context(&db).await, user.id, content_id)
                    .await;

            assert!(
                matches!(result, Err(RequestContentError::NotRequestable)),
                "{result:?}"
            );
        }
    }
}

mod submit_to_sources {
    use super::*;

    #[database_test]
    async fn has_every_radarr_source_add_the_movie(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let mut radarrs = Vec::new();
        for movie_id in [MOVIE_ID, 8] {
            let radarr = FakeServarr::radarr().await;
            let source_id = support::create_app_source(&db, &radarr).await;
            radarr.answer_movie_lookup(TMDB_ID, None).await;
            radarr.accept_new_movies(movie_id).await;
            radarrs.push((source_id, movie_id, radarr));
        }
        let content_id = create_amelie(&db).await;
        request(&db, &user, content_id).await;

        run_jobs(&db).await;

        let mut expected: Vec<_> = radarrs
            .iter()
            .map(|(source_id, movie_id, _)| (*source_id, *movie_id))
            .collect();
        expected.sort_by_key(|(source_id, _)| source_id.to_string());
        let mut saved = source_requests(&db, content_id).await;
        saved.sort_by_key(|(source_id, _)| source_id.to_string());
        assert_eq!(saved, expected);
        assert_eq!(submit_jobs(&db).await, [("completed".to_owned(), 1)]);
    }

    #[database_test]
    async fn has_every_chaptarr_source_add_the_book_and_no_radarr_source(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let radarr = FakeServarr::radarr().await;
        support::create_app_source(&db, &radarr).await;
        let mut expected = Vec::new();
        let mut chaptarrs = Vec::new();
        for book_id in [10, 11] {
            let chaptarr = FakeServarr::chaptarr().await;
            let source_id = support::create_app_source(&db, &chaptarr).await;
            // One has the Book already, which it names by another Hardcover ID
            let has_book = (book_id == 11).then_some(book_id);
            chaptarr
                .answer_book_lookup(
                    HARDCOVER_ID,
                    Some(looked_up_book("Frankenstein", 23293, has_book, true)),
                )
                .await;
            chaptarr.accept_new_books(book_id).await;
            expected.push((source_id, book_id));
            chaptarrs.push(chaptarr);
        }
        let content_id = create_frankenstein(&db).await;
        request(&db, &user, content_id).await;

        run_jobs(&db).await;

        expected.sort_by_key(|(source_id, _)| source_id.to_string());
        let mut saved = source_requests(&db, content_id).await;
        saved.sort_by_key(|(source_id, _)| source_id.to_string());
        assert_eq!(saved, expected);
        assert_eq!(submit_jobs(&db).await, [("completed".to_owned(), 1)]);
        assert_eq!(radarr.server.received_requests().await.unwrap().len(), 0);
    }

    #[database_test]
    async fn has_every_sonarr_source_add_the_tv_show(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let sonarr = FakeServarr::sonarr().await;
        let source_id = support::create_app_source(&db, &sonarr).await;
        sonarr.answer_series_lookup(CHERNOBYL_TMDB_ID, None).await;
        sonarr.accept_new_series(SERIES_ID).await;
        let content_id = create_chernobyl(&db).await;
        request(&db, &user, content_id).await;

        run_jobs(&db).await;

        assert_eq!(
            source_requests(&db, content_id).await,
            [(source_id, SERIES_ID)]
        );
        assert_eq!(submit_jobs(&db).await, [("completed".to_owned(), 1)]);
    }

    #[database_test]
    async fn tries_again_when_sonarr_doesnt_know_the_tv_show(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let sonarr = FakeServarr::sonarr().await;
        support::create_app_source(&db, &sonarr).await;
        sonarr
            .answer_series_lookup_with(CHERNOBYL_TMDB_ID, vec![])
            .await;
        let content_id = create_chernobyl(&db).await;
        request(&db, &user, content_id).await;

        run_jobs(&db).await;

        assert_eq!(source_requests(&db, content_id).await, []);
        assert_eq!(submit_jobs(&db).await, [("available".to_owned(), 1)]);
    }

    #[database_test]
    async fn tries_again_while_chaptarr_prepares_the_author(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let chaptarr = FakeServarr::chaptarr().await;
        support::create_app_source(&db, &chaptarr).await;
        chaptarr
            .answer_book_lookup(
                HARDCOVER_ID,
                Some(looked_up_book("Frankenstein", 23293, None, false)),
            )
            .await;
        chaptarr.prepare_new_authors().await;
        let content_id = create_frankenstein(&db).await;
        request(&db, &user, content_id).await;

        run_jobs(&db).await;

        assert_eq!(source_requests(&db, content_id).await, []);
        assert_eq!(submit_jobs(&db).await, [("available".to_owned(), 1)]);
    }

    #[database_test]
    async fn tries_again_the_sources_that_failed(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let working = FakeServarr::radarr().await;
        let working_id = support::create_app_source(&db, &working).await;
        working.answer_movie_lookup(TMDB_ID, None).await;
        working.accept_new_movies(MOVIE_ID).await;
        // Refuses to add the Movie
        let failing = FakeServarr::radarr().await;
        support::create_app_source(&db, &failing).await;
        failing.answer_movie_lookup(TMDB_ID, None).await;
        let content_id = create_amelie(&db).await;
        request(&db, &user, content_id).await;

        run_jobs(&db).await;

        assert_eq!(
            source_requests(&db, content_id).await,
            [(working_id, MOVIE_ID)]
        );
        assert_eq!(submit_jobs(&db).await, [("available".to_owned(), 1)]);
    }
}

mod sync_content_requests_with_sources {
    use super::*;

    /// The path of Amélie's file, relative to the Radarr Source's root folder
    const AMELIE_FILE: &str = "Amélie (2001)/Amélie (2001).mkv";

    /// Requests Amélie for the User from a Radarr Source whose root folder WatchClub sees in
    /// `folder`, and returns the Content and the Radarr.
    async fn request_amelie_from_radarr_in(
        db: &Pool,
        user: &CurrentUser,
        folder: &TempDir,
    ) -> (ContentId, FakeServarr) {
        let radarr = FakeServarr::radarr().await;
        let configuration = radarr
            .source_configuration_in(folder.path().to_str().unwrap())
            .await;
        sources::servarr::create(
            &support::app_context(db).await,
            configuration,
            &radarr.api_key(),
        )
        .await
        .unwrap();
        radarr.answer_movie_lookup(TMDB_ID, None).await;
        radarr.accept_new_movies(MOVIE_ID).await;
        let content_id = create_amelie(db).await;
        request(db, user, content_id).await;
        run_jobs(db).await;
        (content_id, radarr)
    }

    /// Has the Radarr show that it downloaded Amélie, to `AMELIE_FILE`.
    async fn finish_downloading_amelie(radarr: &FakeServarr) {
        radarr.answer_movie_files(&[MOVIE_ID]).await;
        radarr
            .answer_movie(fake_servarr::movie(
                MOVIE_ID,
                TMDB_ID,
                "Amélie",
                2001,
                AMELIE_FILE,
            ))
            .await;
    }

    /// Returns the number of times the Radarr was asked for Amélie.
    async fn movie_reads(radarr: &FakeServarr) -> usize {
        radarr
            .received_queries("GET", &format!("/api/v3/movie/{MOVIE_ID}"))
            .await
            .len()
    }

    #[database_test]
    async fn saves_what_radarr_shows_of_the_download(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let (content_id, radarr) = request_amelie_from_radarr(&db, &user).await;
        radarr.answer_movie_files(&[]).await;
        radarr
            .answer_queue(vec![queue_entry(MOVIE_ID, "downloading", 480)])
            .await;

        sync_with_sources(&db).await;

        assert_eq!(
            status(&db, &user, content_id).await,
            ContentRequestStatus::Downloading { percent: 52 }
        );
    }

    #[database_test]
    async fn tells_every_app_that_a_download_moved_on(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let context = support::app_context(&db).await;
        let user = support::create_user(&db, "remy").await;
        let onlooker = support::create_user(&db, "colette").await;
        let (content_id, radarr) = request_amelie_from_radarr(&db, &user).await;
        radarr.answer_movie_files(&[]).await;
        radarr
            .answer_queue(vec![queue_entry(MOVIE_ID, "downloading", 480)])
            .await;
        // A User who doesn't follow the Content Request: every app reloads what it shows of it
        let mut changes = Box::pin(context.changes.subscribe(&onlooker));

        requests::sync_content_requests_with_sources(&context)
            .await
            .unwrap();

        assert_eq!(
            changes.next().await,
            Some(Change::Availability { content_id })
        );
    }

    #[database_test]
    async fn keeps_the_download_when_radarr_shows_nothing(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let (content_id, radarr) = request_amelie_from_radarr(&db, &user).await;
        radarr.answer_movie_files(&[]).await;
        radarr
            .answer_queue(vec![queue_entry(MOVIE_ID, "downloading", 480)])
            .await;
        sync_with_sources(&db).await;
        // Radarr lost its download client for a moment
        radarr.server.reset().await;
        radarr.answer_movie_files(&[]).await;
        radarr.answer_queue(vec![]).await;

        sync_with_sources(&db).await;

        assert_eq!(
            status(&db, &user, content_id).await,
            ContentRequestStatus::Downloading { percent: 52 }
        );
    }

    #[database_test]
    async fn asks_radarr_nothing_without_a_request_to_follow(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        support::create_app_source(&db, &radarr).await;

        sync_with_sources(&db).await;

        let calls = radarr.server.received_requests().await.unwrap();
        assert!(calls.is_empty(), "{calls:?}");
    }

    #[database_test]
    async fn brings_in_the_file_radarr_downloaded_and_completes_the_request(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let tmdb = FakeTmdb::start().await;
        tmdb.answer_fixtures().await;
        let user = support::create_user(&db, "remy").await;
        let folder = TempDir::new().unwrap();
        let (content_id, radarr) = request_amelie_from_radarr_in(&db, &user, &folder).await;
        let file = folder.path().join(AMELIE_FILE);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::copy(videos::short(), file).unwrap();
        finish_downloading_amelie(&radarr).await;

        sync_with_sources_using(&db, &tmdb.metadata_providers()).await;

        assert!(matches!(
            availability(&db, &user, content_id).await,
            Availability::InLibrary { .. }
        ));
        let my_requests = requests::list_for_user(&db, user.id, Locale::EnUs)
            .await
            .unwrap();
        assert_eq!(my_requests.ready.len(), 1);
        assert!(my_requests.ready[0].is_unseen);
    }

    #[database_test]
    async fn leaves_a_file_it_couldnt_bring_in_to_the_next_media_import(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        // Radarr shows a file that WatchClub doesn't see
        let folder = TempDir::new().unwrap();
        let (content_id, radarr) = request_amelie_from_radarr_in(&db, &user, &folder).await;
        finish_downloading_amelie(&radarr).await;

        sync_with_sources(&db).await;
        sync_with_sources(&db).await;

        assert_eq!(
            status(&db, &user, content_id).await,
            ContentRequestStatus::Importing
        );
        assert_eq!(movie_reads(&radarr).await, 1);
    }

    #[database_test]
    async fn brings_in_the_books_chaptarr_downloaded_together_and_completes_their_requests(
        db: PgPool,
    ) {
        let db = watch_club::db::instrument(db);
        let hardcover = FakeHardcover::start().await;
        hardcover
            .answer("Book", fake_hardcover::fixture("book"))
            .await;
        let user = support::create_user(&db, "remy").await;
        let folder = TempDir::new().unwrap();
        let chaptarr = FakeServarr::chaptarr().await;
        let configuration = chaptarr
            .source_configuration_in(folder.path().to_str().unwrap())
            .await;
        sources::servarr::create(
            &support::app_context(&db).await,
            configuration,
            &chaptarr.api_key(),
        )
        .await
        .unwrap();
        // Chaptarr has both Books, which it names by other Hardcover IDs
        let mut content_ids = Vec::new();
        let mut files = Vec::new();
        for (hardcover_id, book_id, title) in [
            (28722, 10, "Frankenstein"),
            (379_647, 11, "Pride and Prejudice"),
        ] {
            chaptarr
                .answer_book_lookup(
                    hardcover_id,
                    Some(looked_up_book(title, book_id * 1000, Some(book_id), true)),
                )
                .await;
            let content_id = support::create_content(
                &db,
                ContentType::Book,
                &hardcover_id.to_string(),
                title,
                None,
            )
            .await;
            request(&db, &user, content_id).await;
            content_ids.push(content_id);
            let file = format!("Author/{title}/{title}.epub");
            fs::create_dir_all(folder.path().join(format!("Author/{title}"))).unwrap();
            fs::write(folder.path().join(&file), "an ebook").unwrap();
            files.push(fake_servarr::book_file(book_id, 1, &file));
        }
        run_jobs(&db).await;
        chaptarr
            .answer_ebooks(
                vec![fake_servarr::author(1, "Author", 2)],
                vec![
                    fake_servarr::book(10, 1, "Frankenstein", Some(10_000)),
                    fake_servarr::book(11, 1, "Pride and Prejudice", Some(11_000)),
                ],
                files,
            )
            .await;

        sync_with_sources_using(&db, &hardcover.metadata_providers()).await;

        for content_id in content_ids {
            assert!(matches!(
                availability(&db, &user, content_id).await,
                Availability::InLibrary { .. }
            ));
        }
        let my_requests = requests::list_for_user(&db, user.id, Locale::EnUs)
            .await
            .unwrap();
        assert_eq!(my_requests.ready.len(), 2);
        // One import, which lists Chaptarr's authors once
        assert_eq!(
            chaptarr
                .received_queries("GET", "/ebook/api/v1/author")
                .await
                .len(),
            1
        );
    }

    #[database_test]
    async fn brings_in_each_episode_sonarr_downloads_and_completes_once_it_has_them_all(
        db: PgPool,
    ) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let folder = TempDir::new().unwrap();
        let sonarr = FakeServarr::sonarr().await;
        let configuration = sonarr
            .source_configuration_in(folder.path().to_str().unwrap())
            .await;
        sources::servarr::create(
            &support::app_context(&db).await,
            configuration,
            &sonarr.api_key(),
        )
        .await
        .unwrap();
        sonarr.answer_series_lookup(CHERNOBYL_TMDB_ID, None).await;
        sonarr.accept_new_series(SERIES_ID).await;
        sonarr.accept_commands().await;
        let content_id = create_chernobyl(&db).await;
        let episodes: Vec<(i32, i32, &str)> = (1..=5).map(|number| (1, number, "")).collect();
        support::add_episodes(&db, content_id, &episodes).await;
        request(&db, &user, content_id).await;
        run_jobs(&db).await;
        sonarr
            .answer_one_series(fake_servarr::series(
                SERIES_ID,
                CHERNOBYL_TMDB_ID,
                "Chernobyl",
            ))
            .await;
        // Sonarr has 2 of the 5 episodes, and downloads a third
        let episode_file =
            |number: i32| format!("Chernobyl/Season 01/Chernobyl - S01E0{number}.mkv");
        let episodes_with_files = |count: i32| {
            (1..=5)
                .map(|number| {
                    let file = (number <= count).then(|| episode_file(number));
                    fake_servarr::episode(1, number, "", file.as_deref())
                })
                .collect::<Vec<_>>()
        };
        for number in 1..=2 {
            let file = folder.path().join(episode_file(number));
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::copy(videos::short(), file).unwrap();
        }
        sonarr
            .answer_episodes(SERIES_ID, episodes_with_files(2))
            .await;
        sonarr
            .answer_queue(vec![fake_servarr::episode_queue_entry(
                fake_servarr::episode_id(1, 3),
                "downloading",
                500,
            )])
            .await;

        sync_with_sources(&db).await;

        assert!(matches!(
            availability(&db, &user, content_id).await,
            Availability::InLibrary { .. }
        ));
        let my_requests = requests::list_for_user(&db, user.id, Locale::EnUs)
            .await
            .unwrap();
        assert_eq!(my_requests.ready, []);
        assert_eq!(
            my_requests.on_the_way[0].status,
            ContentRequestStatus::Downloading { percent: 50 }
        );

        // Sonarr has every episode
        for number in 3..=5 {
            fs::copy(videos::short(), folder.path().join(episode_file(number))).unwrap();
        }
        sonarr.server.reset().await;
        sonarr
            .answer_one_series(fake_servarr::series(
                SERIES_ID,
                CHERNOBYL_TMDB_ID,
                "Chernobyl",
            ))
            .await;
        sonarr
            .answer_episodes(SERIES_ID, episodes_with_files(5))
            .await;

        sync_with_sources(&db).await;

        let my_requests = requests::list_for_user(&db, user.id, Locale::EnUs)
            .await
            .unwrap();
        assert_eq!(my_requests.ready.len(), 1);
        assert_eq!(episode_files(&db, content_id).await, 5);
    }

    /// Returns the number of the TV Show's episodes with a Media File.
    async fn episode_files(db: &Pool, content_id: ContentId) -> i64 {
        sqlx::query_scalar!(
            r#"
            SELECT count(DISTINCT m.id) AS "count!"
            FROM media m
            JOIN media_parts p ON p.media_id = m.id
            JOIN media_file_parts f ON f.media_part_id = p.id
            WHERE m.content_id = $1
            "#,
            content_id as ContentId,
        )
        .fetch_one(db)
        .await
        .unwrap()
    }

    #[database_test]
    async fn completes_the_requests_a_source_downloaded_once_in_the_library_which_are_unseen_again(
        db: PgPool,
    ) {
        let db = watch_club::db::instrument(db);
        let requester = support::create_user(&db, "remy").await;
        let subscriber = support::create_user(&db, "colette").await;
        let content_id = create_amelie(&db).await;
        request(&db, &requester, content_id).await;
        request(&db, &subscriber, content_id).await;
        for user in [&requester, &subscriber] {
            requests::mark_content_requests_seen(&support::app_context(&db).await, user.id)
                .await
                .unwrap();
        }
        support::add_to_library(&db, content_id).await;
        support::finish_download(&db, content_id).await;

        sync_with_sources(&db).await;

        for user in [&requester, &subscriber] {
            assert_eq!(requests::count_unseen(&db, user.id).await.unwrap(), 1);
            let my_requests = requests::list_for_user(&db, user.id, Locale::EnUs)
                .await
                .unwrap();
            assert_eq!(my_requests.ready.len(), 1);
            assert!(my_requests.ready[0].is_unseen);
            assert_eq!(my_requests.on_the_way, []);
        }
    }

    #[database_test]
    async fn leaves_on_the_way_a_requested_movie_that_came_in_another_way(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let content_id = create_amelie(&db).await;
        request(&db, &user, content_id).await;
        // From a folder, which no Source Request asked for
        support::add_to_library(&db, content_id).await;

        sync_with_sources(&db).await;

        let my_requests = requests::list_for_user(&db, user.id, Locale::EnUs)
            .await
            .unwrap();
        assert_eq!(my_requests.ready, []);
        assert_eq!(my_requests.on_the_way.len(), 1);
    }
}

mod my_requests {
    use super::*;

    async fn list(db: &Pool, user: &CurrentUser) -> MyRequests {
        requests::list_for_user(db, user.id, Locale::FrFr)
            .await
            .unwrap()
    }

    /// Returns the titles of the ready and on the way Content Requests, in order.
    fn titles(my_requests: &MyRequests) -> (Vec<&str>, Vec<&str>) {
        (
            my_requests
                .ready
                .iter()
                .map(|request| request.content.title.as_str())
                .collect(),
            my_requests
                .on_the_way
                .iter()
                .map(|request| request.content.title.as_str())
                .collect(),
        )
    }

    #[database_test]
    async fn lists_the_ready_requests_then_those_on_the_way_the_last_followed_first(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let mut content_ids = Vec::new();
        for (tmdb_id, title) in [("1", "Alien"), ("2", "Brazil"), ("3", "Casablanca")] {
            let content_id =
                support::create_content(&db, ContentType::Movie, tmdb_id, title, None).await;
            request(&db, &user, content_id).await;
            content_ids.push(content_id);
        }
        support::add_to_library(&db, content_ids[0]).await;
        support::finish_download(&db, content_ids[0]).await;
        sync_with_sources(&db).await;

        let my_requests = list(&db, &user).await;

        assert_eq!(
            titles(&my_requests),
            (vec!["Alien"], vec!["Casablanca", "Brazil"])
        );
    }

    #[database_test]
    async fn lists_the_unseen_requests_first(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let alien = support::create_content(&db, ContentType::Movie, "1", "Alien", None).await;
        request(&db, &user, alien).await;
        requests::mark_content_requests_seen(&support::app_context(&db).await, user.id)
            .await
            .unwrap();
        let brazil = support::create_content(&db, ContentType::Movie, "2", "Brazil", None).await;
        request(&db, &user, brazil).await;

        let my_requests = list(&db, &user).await;

        let unseen: Vec<_> = my_requests
            .on_the_way
            .iter()
            .map(|request| (request.content.title.as_str(), request.is_unseen))
            .collect();
        assert_eq!(unseen, [("Brazil", true), ("Alien", false)]);
    }

    #[database_test]
    async fn no_request_is_unseen_once_the_user_saw_them(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let content_id = create_amelie(&db).await;
        request(&db, &user, content_id).await;
        support::add_to_library(&db, content_id).await;
        support::finish_download(&db, content_id).await;
        sync_with_sources(&db).await;

        requests::mark_content_requests_seen(&support::app_context(&db).await, user.id)
            .await
            .unwrap();

        assert_eq!(requests::count_unseen(&db, user.id).await.unwrap(), 0);
        assert!(!list(&db, &user).await.ready[0].is_unseen);
    }

    #[database_test]
    async fn leaves_out_a_request_the_user_stopped_getting_notified_about(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let requester = support::create_user(&db, "remy").await;
        let subscriber = support::create_user(&db, "colette").await;
        let content_id = create_amelie(&db).await;
        request(&db, &requester, content_id).await;
        request(&db, &subscriber, content_id).await;

        requests::stop_getting_notified(&support::app_context(&db).await, requester.id, content_id)
            .await
            .unwrap();

        assert_eq!(list(&db, &requester).await, MyRequests::default());
        assert_eq!(list(&db, &subscriber).await.on_the_way.len(), 1);
    }

    #[database_test]
    async fn counts_a_tv_shows_aired_episodes_and_those_in_the_library(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let content_id = create_chernobyl(&db).await;
        let episodes = support::add_episodes(
            &db,
            content_id,
            &[(1, 1, ""), (1, 2, ""), (1, 3, ""), (1, 4, ""), (1, 5, "")],
        )
        .await;
        for (media_id, release_date) in episodes.iter().zip([
            Some("2019-05-06"),
            Some("2019-05-13"),
            Some("2019-05-20"),
            Some("2999-01-01"),
            None,
        ]) {
            sqlx::query!(
                "UPDATE media SET release_date = $2::text::date WHERE id = $1",
                media_id as &MediaId,
                release_date,
            )
            .execute(&db)
            .await
            .unwrap();
        }
        request(&db, &user, content_id).await;
        let source_id = support::create_filesystem_source(&db, MediaType::TvShowEpisode).await;
        // One file holds two episodes, and another one that didn't air yet
        let two_episodes = support::create_media_file(&db, source_id, "S01E01-E02.mkv").await;
        for media_id in &episodes[..2] {
            support::hold_part(&db, two_episodes, *media_id, 1).await;
        }
        let not_aired = support::create_media_file(&db, source_id, "S01E04.mkv").await;
        support::hold_part(&db, not_aired, episodes[3], 1).await;

        let my_requests = list(&db, &user).await;

        assert_eq!(
            my_requests.on_the_way[0].episodes,
            Some(EpisodeCounts { aired: 3, ready: 2 })
        );
    }
}
