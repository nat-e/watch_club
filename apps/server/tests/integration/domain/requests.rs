//! Content Requests, through `domain::requests`: requesting a Content and what its page offers, My
//! Requests, and the jobs that submit Content Requests to Radarr and bring them up to date.

use sqlx::PgPool;
use watch_club::{
    db::Pool,
    domain::{
        accounts::{preferences::Locale, users::CurrentUser},
        contents::{ContentId, ContentType},
        requests::{self, Availability, ContentRequestStatus, MyRequests, RequestContentError},
        sources::SourceId,
    },
    jobs,
};
use watch_club_test_macros::database_test;

use crate::support::{self, FakeServarr, fake_servarr::queue_entry};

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

/// Returns what the Content's page offers the User.
async fn availability(db: &Pool, user: &CurrentUser, content_id: ContentId) -> Availability {
    requests::availability(db, user.id, content_id)
        .await
        .unwrap()
        .unwrap()
}

/// Returns what the Content's page shows the User who follows its Content Request.
async fn status(db: &Pool, user: &CurrentUser, content_id: ContentId) -> ContentRequestStatus {
    match availability(db, user, content_id).await {
        Availability::Requested { status } => status,
        other => panic!("the User doesn't follow the Content Request: {other:?}"),
    }
}

async fn request(db: &Pool, user: &CurrentUser, content_id: ContentId) {
    requests::request_content(db, user.id, content_id)
        .await
        .unwrap();
}

async fn run_jobs(db: &Pool) {
    jobs::run_available(&support::job_context(db))
        .await
        .unwrap();
}

async fn refresh(db: &Pool) {
    requests::refresh(db, &support::encryption_key(), &support::http_client())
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
    support::create_radarr_source(db, &radarr).await;
    radarr.answer_movie_lookup(TMDB_ID, None).await;
    radarr.accept_new_movies(MOVIE_ID).await;
    radarr.accept_commands().await;
    let content_id = create_amelie(db).await;
    request(db, user, content_id).await;
    run_jobs(db).await;
    (content_id, radarr)
}

mod availability {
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
        support::add_movie_to_library(&db, content_id).await;

        assert_eq!(
            availability(&db, &user, content_id).await,
            Availability::InLibrary
        );
    }

    #[database_test]
    async fn is_unrequestable_for_a_tv_show(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let content_id =
            support::create_content(&db, ContentType::TvShow, "87108", "Chernobyl", None).await;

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
        requests::mark_seen(&db, user.id).await.unwrap();
        let after = requests::count_unseen(&db, user.id).await.unwrap();

        assert_eq!((before, after), (1, 0));
        assert_eq!(requests::count_unseen(&db, requester.id).await.unwrap(), 1);
    }

    #[database_test]
    async fn refuses_a_movie_in_the_library_and_a_tv_show(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let movie_id = create_amelie(&db).await;
        support::add_movie_to_library(&db, movie_id).await;
        let tv_show_id =
            support::create_content(&db, ContentType::TvShow, "87108", "Chernobyl", None).await;

        for content_id in [movie_id, tv_show_id] {
            let result = requests::request_content(&db, user.id, content_id).await;

            assert!(
                matches!(result, Err(RequestContentError::NotRequestable)),
                "{result:?}"
            );
        }
    }
}

mod submit {
    use super::*;

    #[database_test]
    async fn has_every_radarr_source_add_the_movie(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let mut radarrs = Vec::new();
        for movie_id in [MOVIE_ID, 8] {
            let radarr = FakeServarr::radarr().await;
            let source_id = support::create_radarr_source(&db, &radarr).await;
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
    async fn tries_again_the_sources_that_failed(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let working = FakeServarr::radarr().await;
        let working_id = support::create_radarr_source(&db, &working).await;
        working.answer_movie_lookup(TMDB_ID, None).await;
        working.accept_new_movies(MOVIE_ID).await;
        // Refuses to add the Movie
        let failing = FakeServarr::radarr().await;
        support::create_radarr_source(&db, &failing).await;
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

mod refresh {
    use super::*;

    #[database_test]
    async fn saves_what_radarr_shows_of_the_download(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let (content_id, radarr) = request_amelie_from_radarr(&db, &user).await;
        radarr.answer_movie(MOVIE_ID, false).await;
        radarr
            .answer_queue(MOVIE_ID, vec![queue_entry("downloading", 480)])
            .await;

        refresh(&db).await;

        assert_eq!(
            status(&db, &user, content_id).await,
            ContentRequestStatus::Downloading { percent: 52 }
        );
    }

    #[database_test]
    async fn keeps_the_download_when_radarr_shows_nothing(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let (content_id, radarr) = request_amelie_from_radarr(&db, &user).await;
        radarr.answer_movie(MOVIE_ID, false).await;
        radarr
            .answer_queue(MOVIE_ID, vec![queue_entry("downloading", 480)])
            .await;
        refresh(&db).await;
        // Radarr lost its download client for a moment
        radarr.server.reset().await;
        radarr.answer_movie(MOVIE_ID, false).await;
        radarr.answer_queue(MOVIE_ID, vec![]).await;

        refresh(&db).await;

        assert_eq!(
            status(&db, &user, content_id).await,
            ContentRequestStatus::Downloading { percent: 52 }
        );
    }

    #[database_test]
    async fn completes_the_requests_whose_movie_is_in_the_library_which_are_unseen_again(
        db: PgPool,
    ) {
        let db = watch_club::db::instrument(db);
        let requester = support::create_user(&db, "remy").await;
        let subscriber = support::create_user(&db, "colette").await;
        let content_id = create_amelie(&db).await;
        request(&db, &requester, content_id).await;
        request(&db, &subscriber, content_id).await;
        for user in [&requester, &subscriber] {
            requests::mark_seen(&db, user.id).await.unwrap();
        }
        support::add_movie_to_library(&db, content_id).await;

        refresh(&db).await;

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
        support::add_movie_to_library(&db, content_ids[0]).await;
        refresh(&db).await;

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
        requests::mark_seen(&db, user.id).await.unwrap();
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
        support::add_movie_to_library(&db, content_id).await;
        refresh(&db).await;

        requests::mark_seen(&db, user.id).await.unwrap();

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

        requests::stop_getting_notified(&db, requester.id, content_id)
            .await
            .unwrap();

        assert_eq!(list(&db, &requester).await, MyRequests::default());
        assert_eq!(list(&db, &subscriber).await.on_the_way.len(), 1);
    }
}
