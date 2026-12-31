//! Content Requests, through `domain::requests`: requesting a Content and what its page offers, My
//! Requests, and the jobs that submit Content Requests to the Automation Apps and bring them up to
//! date.

use std::fs;

use futures_util::StreamExt as _;
use serde_json::json;
use sqlx::PgPool;
use tempfile::TempDir;
use watch_club::{
    AppContext,
    changes::Change,
    db::Pool,
    domain::{
        accounts::{preferences::Locale, users::CurrentUser},
        contents::{ContentId, ContentType, MediaId, MediaType, metadata::MetadataProviders},
        requests::{
            self, Availability, ContentRequestStatus, EpisodeCounts, MyRequests,
            NotRequestableReason, RequestContentError, RequestableContents,
        },
        sources::{self, SourceId, servarr::ServarrAppKind},
    },
    jobs,
};
use watch_club_test_macros::database_test;

use crate::support::{
    self, FakeHardcover, FakeServarr, FakeSportarr, FakeTmdb, fake_hardcover,
    fake_servarr::{self, looked_up_book, queue_entry},
    fake_sportarr, videos,
};

/// Adélie's TMDB ID
const TMDB_ID: u32 = 9_000_001;

/// Radarr's ID of Adélie
const MOVIE_ID: i32 = 7;

/// Saves Adélie, a Movie that isn't in the Library, and returns its ID.
async fn create_adelie(db: &Pool) -> ContentId {
    support::create_content(
        db,
        ContentType::Movie,
        &TMDB_ID.to_string(),
        "Adélie",
        Some("2003-10-08"),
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

/// Cinder Cove's TMDB ID
const CINDER_COVE_TMDB_ID: u32 = 9_000_002;

/// Sonarr's ID of Cinder Cove
const SERIES_ID: i32 = 3;

/// Saves Cinder Cove, a TV Show that isn't in the Library, and returns its ID.
async fn create_cinder_cove(db: &Pool) -> ContentId {
    support::create_content(
        db,
        ContentType::TvShow,
        &CINDER_COVE_TMDB_ID.to_string(),
        "Cinder Cove",
        Some("2017-03-07"),
    )
    .await
}

/// ICF 109's sportarr.net ID
const SPORTARR_ID: &str = "ev-9000002";

/// Sportarr's ID of ICF 109, which `fake_servarr::fighting_event` gives it
const EVENT_ID: i32 = 1;

/// Saves ICF 109, a Sports Event that isn't in the Library, and returns its ID.
async fn create_icf_109(db: &Pool) -> ContentId {
    support::create_content(db, ContentType::SportsEvent, SPORTARR_ID, "ICF 109", None).await
}

/// Starts a sportarr.net that knows ICF 109, of the league `lg-900002`.
async fn sportarr_net_with_icf_109() -> FakeSportarr {
    let sportarr_net = FakeSportarr::start().await;
    let mut event = fake_sportarr::fixture("event");
    event["data"][0]["idEvent"] = json!(SPORTARR_ID);
    event["data"][0]["strEvent"] = json!("ICF 109");
    event["data"][0]["idLeague"] = json!("lg-900002");
    event["data"][0]["strLeague"] = json!("ICF");
    sportarr_net
        .answer(&format!("/lookup/event/{SPORTARR_ID}"), event)
        .await;
    sportarr_net
}

/// Has the Sportarr, which has the league `lg-900002`, take new events, and give them this Sportarr
/// ID.
async fn accept_icf_events(sportarr: &FakeServarr, event_id: i32) {
    sportarr
        .answer_leagues(vec![fake_servarr::league(5, "lg-900002", "Combat")])
        .await;
    sportarr.accept_new_events(event_id).await;
}

/// What the button offers for a Content that no Source can download
const NO_SOURCE: Availability = Availability::NotRequestable {
    reason: NotRequestableReason::NoSource,
};

/// Returns what the Content's Play or Request button offers the User, on an Instance that lets them
/// request every Content.
async fn availability(db: &Pool, user: &CurrentUser, content_id: ContentId) -> Availability {
    availability_among(db, RequestableContents::All, user, content_id).await
}

/// Returns what the Content's Play or Request button offers the User, on an Instance that lets them
/// request these Contents.
async fn availability_among(
    db: &Pool,
    requestable_contents: RequestableContents,
    user: &CurrentUser,
    content_id: ContentId,
) -> Availability {
    let mut availabilities =
        requests::availability_by_content(db, requestable_contents, user.id, &[content_id])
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

/// Has the User request the Content, which a Source can download.
async fn request(db: &Pool, user: &CurrentUser, content_id: ContentId) {
    support::request_content(db, user.id, content_id).await;
}

/// Has the User request the Content, whether a Source can download it or not.
async fn try_to_request(
    db: &Pool,
    user: &CurrentUser,
    content_id: ContentId,
) -> Result<(), RequestContentError> {
    requests::request_content(&support::app_context(db).await, user.id, content_id).await
}

/// Deletes every Source, as the Instance Administrator does.
async fn delete_sources(db: &Pool) {
    let context = support::app_context(db).await;
    for source in sources::list(db).await.unwrap() {
        sources::delete(&context, source.id()).await.unwrap();
    }
}

async fn run_jobs(db: &Pool) {
    run_jobs_using(db, &support::unreachable_metadata_providers()).await;
}

/// Runs the jobs, which read Content at these Metadata Providers.
async fn run_jobs_using(db: &Pool, metadata_providers: &MetadataProviders) {
    jobs::run_due_jobs_until_idle(&support::app_context_with(db, metadata_providers.clone()).await)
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

/// Requests Adélie for the User, and has a Radarr Source add it, which it returns, with the
/// Movie's ID.
async fn request_adelie_from_radarr(db: &Pool, user: &CurrentUser) -> (ContentId, FakeServarr) {
    let radarr = FakeServarr::radarr().await;
    support::create_app_source(db, &radarr).await;
    radarr.answer_movie_lookup(TMDB_ID, None).await;
    radarr.accept_new_movies(MOVIE_ID).await;
    radarr.accept_commands().await;
    let content_id = create_adelie(db).await;
    request(db, user, content_id).await;
    run_jobs(db).await;
    (content_id, radarr)
}

mod availability_by_content {
    use super::*;

    /// Creates a Content of each type, with the only app whose Source can download it.
    async fn create_content_of_each_type(db: &Pool) -> [(ContentId, ServarrAppKind); 4] {
        [
            (create_adelie(db).await, ServarrAppKind::Radarr),
            (create_cinder_cove(db).await, ServarrAppKind::Sonarr),
            (create_icf_109(db).await, ServarrAppKind::Sportarr),
            (create_frankenstein(db).await, ServarrAppKind::Chaptarr),
        ]
    }

    #[database_test]
    async fn is_requestable_only_with_a_source_of_the_app_that_downloads_the_type(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let contents = create_content_of_each_type(&db).await;
        // A folder downloads nothing
        support::create_filesystem_source(&db, MediaType::Movie).await;

        for (_, connected_app) in contents {
            let source_id = support::create_unreachable_app_source(&db, connected_app).await;
            for (content_id, downloader) in contents {
                let expected = if downloader == connected_app {
                    Availability::Requestable
                } else {
                    NO_SOURCE
                };
                assert_eq!(
                    availability(&db, &user, content_id).await,
                    expected,
                    "{downloader:?}'s Content with {connected_app:?}"
                );
            }
            sources::delete(&support::app_context(&db).await, source_id)
                .await
                .unwrap();
        }
    }

    #[database_test]
    async fn is_not_requestable_without_any_source(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;

        for (content_id, downloader) in create_content_of_each_type(&db).await {
            assert_eq!(
                availability(&db, &user, content_id).await,
                NO_SOURCE,
                "{downloader:?}'s Content"
            );
        }
    }

    #[database_test]
    async fn is_in_the_library_without_an_app_that_downloads_the_type(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let content_id = create_adelie(&db).await;
        support::add_to_library(&db, content_id).await;

        assert_eq!(
            availability(&db, &user, content_id).await,
            Availability::InLibrary
        );
    }

    #[database_test]
    async fn stays_the_status_of_a_request_whose_source_was_deleted(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let requester = support::create_user(&db, "remy").await;
        let other = support::create_user(&db, "colette").await;
        let content_id = create_adelie(&db).await;
        request(&db, &requester, content_id).await;

        delete_sources(&db).await;

        assert_eq!(
            status(&db, &requester, content_id).await,
            ContentRequestStatus::Searching
        );
        assert_eq!(availability(&db, &other, content_id).await, NO_SOURCE);
    }

    #[database_test]
    async fn is_requestable_for_a_movie_somebody_else_requested(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let requester = support::create_user(&db, "remy").await;
        let user = support::create_user(&db, "colette").await;
        let content_id = create_adelie(&db).await;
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
        let content_id = create_adelie(&db).await;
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
        let content_id = create_adelie(&db).await;
        request(&db, &user, content_id).await;
        support::add_to_library(&db, content_id).await;

        assert_eq!(
            availability(&db, &user, content_id).await,
            Availability::InLibrary
        );
    }

    #[database_test]
    async fn reads_what_several_contents_offer_at_once(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let requested_id = create_adelie(&db).await;
        let in_library_id = create_frankenstein(&db).await;
        support::add_to_library(&db, in_library_id).await;
        let requestable_id =
            support::create_content(&db, ContentType::Movie, "9000006", "Brambles", None).await;
        request(&db, &user, requested_id).await;

        let availabilities = requests::availability_by_content(
            &db,
            RequestableContents::All,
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
        assert_eq!(availabilities[&in_library_id], Availability::InLibrary);
        assert_eq!(availabilities[&requestable_id], Availability::Requestable);
    }
}

mod request_content {
    use super::*;

    #[database_test]
    async fn creates_the_content_request_and_queues_its_submission(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let content_id = create_adelie(&db).await;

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
        let content_id = create_adelie(&db).await;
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
        let content_id = create_adelie(&db).await;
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
        let content_id = create_adelie(&db).await;
        support::create_unreachable_app_source(&db, ServarrAppKind::Radarr).await;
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
    async fn refuses_a_movie_in_the_library(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let movie_id = create_adelie(&db).await;
        support::add_to_library(&db, movie_id).await;

        let result = try_to_request(&db, &user, movie_id).await;

        assert!(
            matches!(result, Err(RequestContentError::NotRequestable)),
            "{result:?}"
        );
    }

    #[database_test]
    async fn refuses_a_content_no_source_can_download(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        support::create_unreachable_app_source(&db, ServarrAppKind::Radarr).await;
        let content_id = create_frankenstein(&db).await;

        let result = try_to_request(&db, &user, content_id).await;

        assert!(
            matches!(result, Err(RequestContentError::NotRequestable)),
            "{result:?}"
        );
        assert_eq!(
            requests::list_for_user(&db, user.id, Locale::EnUs)
                .await
                .unwrap(),
            MyRequests::default()
        );
        assert_eq!(submit_jobs(&db).await, []);
    }

    #[database_test]
    async fn keeps_a_request_whose_source_was_deleted_but_refuses_new_subscribers(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let requester = support::create_user(&db, "remy").await;
        let other = support::create_user(&db, "colette").await;
        let content_id = create_adelie(&db).await;
        request(&db, &requester, content_id).await;
        delete_sources(&db).await;

        let again = try_to_request(&db, &requester, content_id).await;
        let by_another = try_to_request(&db, &other, content_id).await;

        assert!(matches!(again, Ok(())), "{again:?}");
        assert!(
            matches!(by_another, Err(RequestContentError::NotRequestable)),
            "{by_another:?}"
        );
        let my_requests = requests::list_for_user(&db, requester.id, Locale::EnUs)
            .await
            .unwrap();
        assert_eq!(my_requests.on_the_way.len(), 1);
    }

    #[database_test]
    async fn refuses_a_user_who_stopped_getting_notified_once_the_source_was_deleted(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let content_id = create_adelie(&db).await;
        request(&db, &user, content_id).await;
        delete_sources(&db).await;
        requests::stop_getting_notified(&support::app_context(&db).await, user.id, content_id)
            .await
            .unwrap();

        let result = try_to_request(&db, &user, content_id).await;

        assert_eq!(availability(&db, &user, content_id).await, NO_SOURCE);
        assert!(
            matches!(result, Err(RequestContentError::NotRequestable)),
            "{result:?}"
        );
    }
}

/// On an Instance that only lets Users request Open Content, as by default.
mod open_contents_only {
    use super::*;

    /// What the button offers for a Content that isn't Open Content
    const NOT_OPEN_CONTENT: Availability = Availability::NotRequestable {
        reason: NotRequestableReason::NotOpenContent,
    };

    /// Battleship Potemkin's TMDB ID, which is on the list of Movies
    const OPEN_MOVIE_TMDB_ID: &str = "643";

    /// Saves an Open Content of each type that has some, and returns their IDs.
    async fn create_open_contents(db: &Pool) -> [ContentId; 3] {
        [
            support::create_content(
                db,
                ContentType::Movie,
                OPEN_MOVIE_TMDB_ID,
                "Battleship Potemkin",
                None,
            )
            .await,
            support::create_content(
                db,
                ContentType::TvShow,
                "84836",
                "BBS: The Documentary",
                None,
            )
            .await,
            create_frankenstein(db).await,
        ]
    }

    /// Creates a Source of every app, so that every type of Content can be downloaded.
    async fn create_every_source(db: &Pool) {
        for app in [
            ServarrAppKind::Radarr,
            ServarrAppKind::Sonarr,
            ServarrAppKind::Sportarr,
            ServarrAppKind::Chaptarr,
        ] {
            support::create_unreachable_app_source(db, app).await;
        }
    }

    /// Returns what the Content's Play or Request button offers the User.
    async fn availability(db: &Pool, user: &CurrentUser, content_id: ContentId) -> Availability {
        availability_among(db, RequestableContents::OpenContentsOnly, user, content_id).await
    }

    /// Has the User request the Content, whether they can or not.
    async fn try_to_request(
        db: &Pool,
        user: &CurrentUser,
        content_id: ContentId,
    ) -> Result<(), RequestContentError> {
        let context = AppContext {
            requestable_contents: RequestableContents::OpenContentsOnly,
            ..support::app_context(db).await
        };
        requests::request_content(&context, user.id, content_id).await
    }

    #[database_test]
    async fn lets_users_request_the_open_content_of_each_list(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        create_every_source(&db).await;

        for content_id in create_open_contents(&db).await {
            assert_eq!(
                availability(&db, &user, content_id).await,
                Availability::Requestable
            );
            try_to_request(&db, &user, content_id).await.unwrap();
            assert_eq!(
                status(&db, &user, content_id).await,
                ContentRequestStatus::Searching
            );
        }
    }

    #[database_test]
    async fn refuses_other_content_and_every_sports_event(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        create_every_source(&db).await;
        // TMDB numbers Movies and TV Shows apart
        let numbered_like_an_open_movie = support::create_content(
            &db,
            ContentType::TvShow,
            OPEN_MOVIE_TMDB_ID,
            "Cinder Cove",
            None,
        )
        .await;

        for content_id in [
            create_adelie(&db).await,
            create_icf_109(&db).await,
            numbered_like_an_open_movie,
        ] {
            let result = try_to_request(&db, &user, content_id).await;

            assert_eq!(availability(&db, &user, content_id).await, NOT_OPEN_CONTENT);
            assert!(
                matches!(result, Err(RequestContentError::NotRequestable)),
                "{result:?}"
            );
        }
        assert_eq!(
            requests::list_for_user(&db, user.id, Locale::EnUs)
                .await
                .unwrap(),
            MyRequests::default()
        );
        assert_eq!(submit_jobs(&db).await, []);
    }

    #[database_test]
    async fn says_no_source_can_download_only_open_content(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let protected_id = create_adelie(&db).await;

        for open_id in create_open_contents(&db).await {
            assert_eq!(availability(&db, &user, open_id).await, NO_SOURCE);
        }
        assert_eq!(
            availability(&db, &user, protected_id).await,
            NOT_OPEN_CONTENT
        );
    }

    #[database_test]
    async fn still_plays_protected_content_in_the_library(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let content_id = create_adelie(&db).await;
        support::add_to_library(&db, content_id).await;

        assert_eq!(
            availability(&db, &user, content_id).await,
            Availability::InLibrary
        );
    }

    #[database_test]
    async fn keeps_an_earlier_request_but_refuses_new_subscribers(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let requester = support::create_user(&db, "remy").await;
        let other = support::create_user(&db, "colette").await;
        let content_id = create_adelie(&db).await;
        // From when the Instance let Users request every Content
        request(&db, &requester, content_id).await;

        let by_another = try_to_request(&db, &other, content_id).await;

        assert_eq!(
            availability(&db, &requester, content_id).await,
            Availability::Requested {
                status: ContentRequestStatus::Searching,
            }
        );
        assert_eq!(
            availability(&db, &other, content_id).await,
            NOT_OPEN_CONTENT
        );
        assert!(
            matches!(by_another, Err(RequestContentError::NotRequestable)),
            "{by_another:?}"
        );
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
        let content_id = create_adelie(&db).await;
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
        sonarr.answer_series_lookup(CINDER_COVE_TMDB_ID, None).await;
        sonarr.accept_new_series(SERIES_ID).await;
        let content_id = create_cinder_cove(&db).await;
        request(&db, &user, content_id).await;

        run_jobs(&db).await;

        assert_eq!(
            source_requests(&db, content_id).await,
            [(source_id, SERIES_ID)]
        );
        assert_eq!(submit_jobs(&db).await, [("completed".to_owned(), 1)]);
    }

    #[database_test]
    async fn has_every_sportarr_source_and_no_other_add_the_sports_event_even_without_a_search(
        db: PgPool,
    ) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let sportarr_net = sportarr_net_with_icf_109().await;
        let radarr = FakeServarr::radarr().await;
        support::create_app_source(&db, &radarr).await;
        let mut expected = Vec::new();
        let mut sportarrs = Vec::new();
        for event_id in [EVENT_ID, 2] {
            // Which can't search, without an answer to it
            let sportarr = FakeServarr::sportarr().await;
            let source_id = support::create_app_source(&db, &sportarr).await;
            accept_icf_events(&sportarr, event_id).await;
            expected.push((source_id, event_id));
            sportarrs.push(sportarr);
        }
        let content_id = create_icf_109(&db).await;
        request(&db, &user, content_id).await;

        run_jobs_using(&db, &sportarr_net.metadata_providers()).await;

        expected.sort_by_key(|(source_id, _)| source_id.to_string());
        let mut saved = source_requests(&db, content_id).await;
        saved.sort_by_key(|(source_id, _)| source_id.to_string());
        assert_eq!(saved, expected);
        assert_eq!(submit_jobs(&db).await, [("completed".to_owned(), 1)]);
        assert_eq!(radarr.server.received_requests().await.unwrap().len(), 0);
        // Asked once for both
        let lookups = sportarr_net.server.received_requests().await.unwrap();
        assert_eq!(lookups.len(), 1);
    }

    #[database_test]
    async fn asks_sportarr_net_nothing_once_the_sportarr_source_was_deleted(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let sportarr_net = sportarr_net_with_icf_109().await;
        let content_id = create_icf_109(&db).await;
        request(&db, &user, content_id).await;
        // Before the job runs
        delete_sources(&db).await;

        run_jobs_using(&db, &sportarr_net.metadata_providers()).await;

        assert_eq!(submit_jobs(&db).await, [("completed".to_owned(), 1)]);
        let lookups = sportarr_net.server.received_requests().await.unwrap();
        assert!(lookups.is_empty(), "{lookups:?}");
    }

    #[database_test]
    async fn tries_again_when_sportarr_net_doesnt_know_the_sports_event(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let sportarr_net = FakeSportarr::start().await;
        sportarr_net
            .answer(
                &format!("/lookup/event/{SPORTARR_ID}"),
                json!({ "data": [] }),
            )
            .await;
        let sportarr = FakeServarr::sportarr().await;
        support::create_app_source(&db, &sportarr).await;
        accept_icf_events(&sportarr, EVENT_ID).await;
        let content_id = create_icf_109(&db).await;
        request(&db, &user, content_id).await;

        run_jobs_using(&db, &sportarr_net.metadata_providers()).await;

        assert_eq!(source_requests(&db, content_id).await, []);
        assert_eq!(submit_jobs(&db).await, [("available".to_owned(), 1)]);
    }

    #[database_test]
    async fn tries_again_when_sonarr_doesnt_know_the_tv_show(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let sonarr = FakeServarr::sonarr().await;
        support::create_app_source(&db, &sonarr).await;
        sonarr
            .answer_series_lookup_with(CINDER_COVE_TMDB_ID, vec![])
            .await;
        let content_id = create_cinder_cove(&db).await;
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
        let content_id = create_adelie(&db).await;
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

    /// The path of Adélie's file, relative to the Radarr Source's root folder
    const ADELIE_FILE: &str = "Adélie (2003)/Adélie (2003).mkv";

    /// Requests Adélie for the User from a Radarr Source whose root folder WatchClub sees in
    /// `folder`, and returns the Content and the Radarr.
    async fn request_adelie_from_radarr_in(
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
        let content_id = create_adelie(db).await;
        request(db, user, content_id).await;
        run_jobs(db).await;
        (content_id, radarr)
    }

    /// Has the Radarr show that it downloaded Adélie, to `ADELIE_FILE`.
    async fn finish_downloading_adelie(radarr: &FakeServarr) {
        radarr.answer_movie_files(&[MOVIE_ID]).await;
        radarr
            .answer_movie(fake_servarr::movie(
                MOVIE_ID,
                TMDB_ID,
                "Adélie",
                2003,
                ADELIE_FILE,
            ))
            .await;
    }

    /// Returns the number of times the Radarr was asked for Adélie.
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
        let (content_id, radarr) = request_adelie_from_radarr(&db, &user).await;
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
        let (content_id, radarr) = request_adelie_from_radarr(&db, &user).await;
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
        let (content_id, radarr) = request_adelie_from_radarr(&db, &user).await;
        radarr.answer_movie_files(&[]).await;
        radarr
            .answer_queue(vec![queue_entry(MOVIE_ID, "downloading", 480)])
            .await;
        sync_with_sources(&db).await;
        // Radarr lost its download client for a moment
        radarr.reset().await;
        radarr
            .answer_movie(fake_servarr::movie_without_file(MOVIE_ID))
            .await;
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
        let (content_id, radarr) = request_adelie_from_radarr_in(&db, &user, &folder).await;
        let file = folder.path().join(ADELIE_FILE);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::copy(videos::short(), file).unwrap();
        finish_downloading_adelie(&radarr).await;

        sync_with_sources_using(&db, &tmdb.metadata_providers()).await;

        assert_eq!(
            availability(&db, &user, content_id).await,
            Availability::InLibrary
        );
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
        let (content_id, radarr) = request_adelie_from_radarr_in(&db, &user, &folder).await;
        finish_downloading_adelie(&radarr).await;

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
            assert_eq!(
                availability(&db, &user, content_id).await,
                Availability::InLibrary
            );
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
        sonarr.answer_series_lookup(CINDER_COVE_TMDB_ID, None).await;
        sonarr.accept_new_series(SERIES_ID).await;
        sonarr.accept_commands().await;
        let content_id = create_cinder_cove(&db).await;
        let episodes: Vec<(i32, i32, &str)> = (1..=5).map(|number| (1, number, "")).collect();
        support::add_episodes(&db, content_id, &episodes).await;
        request(&db, &user, content_id).await;
        run_jobs(&db).await;
        sonarr
            .answer_one_series(fake_servarr::series(
                SERIES_ID,
                CINDER_COVE_TMDB_ID,
                "Cinder Cove",
            ))
            .await;
        // Sonarr has 2 of the 5 episodes, and downloads a third
        let episode_file =
            |number: i32| format!("Cinder Cove/Season 01/Cinder Cove - S01E0{number}.mkv");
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

        assert_eq!(
            availability(&db, &user, content_id).await,
            Availability::InLibrary
        );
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
        sonarr.reset().await;
        sonarr
            .answer_one_series(fake_servarr::series(
                SERIES_ID,
                CINDER_COVE_TMDB_ID,
                "Cinder Cove",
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

    #[database_test]
    async fn brings_in_each_part_sportarr_downloads_and_completes_once_it_has_them_all(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let sportarr_net = sportarr_net_with_icf_109().await;
        let metadata_providers = sportarr_net.metadata_providers();
        let folder = TempDir::new().unwrap();
        let sportarr = FakeServarr::sportarr().await;
        let configuration = sportarr
            .source_configuration_in(folder.path().to_str().unwrap())
            .await;
        sources::servarr::create(
            &support::app_context(&db).await,
            configuration,
            &sportarr.api_key(),
        )
        .await
        .unwrap();
        accept_icf_events(&sportarr, EVENT_ID).await;
        let content_id = create_icf_109(&db).await;
        request(&db, &user, content_id).await;
        run_jobs_using(&db, &metadata_providers).await;
        requests::mark_content_requests_seen(&support::app_context(&db).await, user.id)
            .await
            .unwrap();
        let parts = [(1, "Early Prelims"), (2, "Prelims"), (3, "Main Card")];
        let mut files = Vec::new();
        for (number, name) in parts {
            let file = format!("ICF 109 - pt{number}.mkv");
            fs::copy(videos::short(), folder.path().join(&file)).unwrap();
            files.push(fake_servarr::event_file(&file, Some((number, name))));
        }

        // Sportarr has a Part, and downloads another
        sportarr
            .answer_event(fake_servarr::fighting_event(
                SPORTARR_ID,
                "ICF 109",
                true,
                &files[..1],
            ))
            .await;
        sportarr
            .answer_event_queue(vec![fake_servarr::event_queue_entry(
                EVENT_ID,
                1,
                50.0,
                Some("Prelims"),
            )])
            .await;

        sync_with_sources_using(&db, &metadata_providers).await;

        assert_eq!(
            availability(&db, &user, content_id).await,
            Availability::InLibrary
        );
        let my_requests = requests::list_for_user(&db, user.id, Locale::EnUs)
            .await
            .unwrap();
        assert_eq!(my_requests.ready, []);
        assert_eq!(
            my_requests.on_the_way[0].status,
            ContentRequestStatus::Downloading { percent: 50 }
        );

        // Sportarr has every Part but the Post Show
        sportarr.reset().await;
        sportarr
            .answer_event(fake_servarr::fighting_event(
                SPORTARR_ID,
                "ICF 109",
                true,
                &files,
            ))
            .await;

        sync_with_sources_using(&db, &metadata_providers).await;

        let my_requests = requests::list_for_user(&db, user.id, Locale::EnUs)
            .await
            .unwrap();
        assert_eq!(my_requests.ready.len(), 1);
        assert!(my_requests.ready[0].is_unseen);
        assert_eq!(held_part_numbers(&db, content_id).await, [1, 2, 3]);
    }

    /// Returns the numbers of the Parts of the Content's Media that Media Files hold, in order.
    async fn held_part_numbers(db: &Pool, content_id: ContentId) -> Vec<i32> {
        sqlx::query_scalar!(
            r#"
            SELECT DISTINCT p.number
            FROM media m
            JOIN media_parts p ON p.media_id = m.id
            JOIN media_file_parts f ON f.media_part_id = p.id
            WHERE m.content_id = $1
            ORDER BY p.number
            "#,
            content_id as ContentId,
        )
        .fetch_all(db)
        .await
        .unwrap()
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
        let content_id = create_adelie(&db).await;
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
        let content_id = create_adelie(&db).await;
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

mod content_deleted_in_its_app {
    use super::*;

    /// Has the Content Request look 10 minutes old, past the time it reads Searching.
    async fn age_request(db: &Pool, content_id: ContentId) {
        sqlx::query!(
            "UPDATE content_requests SET inserted_at = now() - interval '10 minutes' WHERE content_id = $1",
            content_id as ContentId,
        )
        .execute(db)
        .await
        .unwrap();
    }

    /// Has the Radarr download the Movie of this Radarr ID, 52% done.
    async fn download_movie(radarr: &FakeServarr, movie_id: i32) {
        radarr.answer_movie_files(&[]).await;
        radarr
            .answer_queue(vec![queue_entry(movie_id, "downloading", 480)])
            .await;
        radarr.accept_commands().await;
    }

    /// Has the Radarr have no Movie.
    async fn delete_every_movie(radarr: &FakeServarr) {
        radarr.reset().await;
        radarr.answer_movie_files(&[]).await;
        radarr.answer_queue(vec![]).await;
    }

    /// Requests Cinder Cove for the User from a Sonarr Source, which has 1 of its 2 episodes, and
    /// brings the Content Request up to date.
    async fn download_half_of_cinder_cove(
        db: &Pool,
        user: &CurrentUser,
    ) -> (ContentId, FakeServarr) {
        let sonarr = FakeServarr::sonarr().await;
        support::create_app_source(db, &sonarr).await;
        sonarr.answer_series_lookup(CINDER_COVE_TMDB_ID, None).await;
        sonarr.accept_new_series(SERIES_ID).await;
        let content_id = create_cinder_cove(db).await;
        request(db, user, content_id).await;
        age_request(db, content_id).await;
        run_jobs(db).await;
        sonarr
            .answer_one_series(fake_servarr::series(
                SERIES_ID,
                CINDER_COVE_TMDB_ID,
                "Cinder Cove",
            ))
            .await;
        sonarr
            .answer_episodes(
                SERIES_ID,
                vec![
                    fake_servarr::episode(1, 1, "", Some("Cinder Cove/S01E01.mkv")),
                    fake_servarr::episode(1, 2, "", None),
                ],
            )
            .await;
        sonarr.answer_queue(vec![]).await;
        sync_with_sources(db).await;
        assert_eq!(
            status(db, user, content_id).await,
            ContentRequestStatus::Downloading { percent: 50 }
        );
        (content_id, sonarr)
    }

    /// Asserts that the next check no longer asks the app about the Content.
    async fn assert_no_longer_asked(db: &Pool, app: &FakeServarr) {
        app.reset().await;

        sync_with_sources(db).await;

        let calls = app.server.received_requests().await.unwrap();
        assert!(calls.is_empty(), "{calls:?}");
    }

    #[database_test]
    async fn reads_not_found_for_a_movie_radarr_was_downloading_and_tells_the_apps(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let context = support::app_context(&db).await;
        let user = support::create_user(&db, "remy").await;
        let (content_id, radarr) = request_adelie_from_radarr(&db, &user).await;
        age_request(&db, content_id).await;
        download_movie(&radarr, MOVIE_ID).await;
        sync_with_sources(&db).await;
        assert_eq!(
            status(&db, &user, content_id).await,
            ContentRequestStatus::Downloading { percent: 52 }
        );
        delete_every_movie(&radarr).await;
        let mut changes = Box::pin(context.changes.subscribe(&user));

        requests::sync_content_requests_with_sources(&context)
            .await
            .unwrap();

        assert_eq!(
            status(&db, &user, content_id).await,
            ContentRequestStatus::NotFound
        );
        assert_eq!(
            changes.next().await,
            Some(Change::Availability { content_id })
        );
        assert_no_longer_asked(&db, &radarr).await;
    }

    #[database_test]
    async fn finds_a_movie_deleted_before_radarr_downloaded_it(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let (_, radarr) = request_adelie_from_radarr(&db, &user).await;
        delete_every_movie(&radarr).await;

        sync_with_sources(&db).await;

        assert_no_longer_asked(&db, &radarr).await;
    }

    #[database_test]
    async fn reads_not_found_for_a_tv_show_sonarr_no_longer_has(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let (content_id, sonarr) = download_half_of_cinder_cove(&db, &user).await;
        sonarr.reset().await;

        sync_with_sources(&db).await;

        assert_eq!(
            status(&db, &user, content_id).await,
            ContentRequestStatus::NotFound
        );
        assert_no_longer_asked(&db, &sonarr).await;
    }

    #[database_test]
    async fn reads_not_found_for_a_sports_event_sportarr_no_longer_has(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let sportarr_net = sportarr_net_with_icf_109().await;
        let sportarr = FakeServarr::sportarr().await;
        support::create_app_source(&db, &sportarr).await;
        accept_icf_events(&sportarr, EVENT_ID).await;
        let content_id = create_icf_109(&db).await;
        request(&db, &user, content_id).await;
        age_request(&db, content_id).await;
        run_jobs_using(&db, &sportarr_net.metadata_providers()).await;
        sportarr
            .answer_event(fake_servarr::sports_event(SPORTARR_ID, "ICF 109", &[]))
            .await;
        sportarr
            .answer_event_queue(vec![fake_servarr::event_queue_entry(
                EVENT_ID, 1, 52.0, None,
            )])
            .await;
        sync_with_sources(&db).await;
        assert_eq!(
            status(&db, &user, content_id).await,
            ContentRequestStatus::Downloading { percent: 52 }
        );
        sportarr.reset().await;

        sync_with_sources(&db).await;

        assert_eq!(
            status(&db, &user, content_id).await,
            ContentRequestStatus::NotFound
        );
        assert_no_longer_asked(&db, &sportarr).await;
    }

    #[database_test]
    async fn reads_not_found_for_a_book_chaptarr_no_longer_has(db: PgPool) {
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
        chaptarr.accept_new_books(10).await;
        let content_id = create_frankenstein(&db).await;
        request(&db, &user, content_id).await;
        age_request(&db, content_id).await;
        run_jobs(&db).await;
        chaptarr
            .answer_ebooks(
                vec![],
                vec![fake_servarr::book(10, 1, "Frankenstein", None)],
                vec![],
            )
            .await;
        chaptarr
            .answer_queue(vec![fake_servarr::book_queue_entry(10, "downloading", 480)])
            .await;
        sync_with_sources(&db).await;
        assert_eq!(
            status(&db, &user, content_id).await,
            ContentRequestStatus::Downloading { percent: 52 }
        );
        chaptarr.reset().await;
        chaptarr.answer_ebooks(vec![], vec![], vec![]).await;

        sync_with_sources(&db).await;

        assert_eq!(
            status(&db, &user, content_id).await,
            ContentRequestStatus::NotFound
        );
        assert_no_longer_asked(&db, &chaptarr).await;
    }

    #[database_test]
    async fn keeps_the_status_while_a_proxy_answers_404_to_everything(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let (content_id, sonarr) = download_half_of_cinder_cove(&db, &user).await;
        sonarr.server.reset().await;

        sync_with_sources(&db).await;

        assert_eq!(
            status(&db, &user, content_id).await,
            ContentRequestStatus::Downloading { percent: 50 }
        );
    }

    #[database_test]
    async fn reads_not_released_before_the_release_date(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let (content_id, radarr) = request_adelie_from_radarr(&db, &user).await;
        sqlx::query!(
            "UPDATE contents SET release_date = '2999-01-01' WHERE id = $1",
            content_id as ContentId,
        )
        .execute(&db)
        .await
        .unwrap();
        download_movie(&radarr, MOVIE_ID).await;
        sync_with_sources(&db).await;
        delete_every_movie(&radarr).await;

        sync_with_sources(&db).await;

        assert_eq!(
            status(&db, &user, content_id).await,
            ContentRequestStatus::NotReleased {
                release_date: "2999-01-01".parse().unwrap()
            }
        );
    }

    #[database_test]
    async fn takes_the_status_from_the_other_source_that_has_the_movie(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let other = FakeServarr::radarr().await;
        support::create_app_source(&db, &other).await;
        other.answer_movie_lookup(TMDB_ID, None).await;
        other.accept_new_movies(MOVIE_ID).await;
        let (content_id, radarr) = request_adelie_from_radarr(&db, &user).await;
        delete_every_movie(&radarr).await;
        // Stuck, the state just above Deleted
        other.answer_movie_files(&[]).await;
        other
            .answer_queue(vec![queue_entry(MOVIE_ID, "warning", 480)])
            .await;

        sync_with_sources(&db).await;

        assert_eq!(
            status(&db, &user, content_id).await,
            ContentRequestStatus::Failed
        );
    }

    #[database_test]
    async fn isnt_asked_for_again_when_the_job_retries_another_source(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        // Refuses to add the Movie, so the job tries again later
        let failing = FakeServarr::radarr().await;
        support::create_app_source(&db, &failing).await;
        failing.answer_movie_lookup(TMDB_ID, None).await;
        let (_, radarr) = request_adelie_from_radarr(&db, &user).await;
        delete_every_movie(&radarr).await;
        sync_with_sources(&db).await;
        radarr.reset().await;
        failing.accept_new_movies(MOVIE_ID).await;
        sqlx::query!("UPDATE jobs SET run_at = now() WHERE kind = 'submit_content_request'")
            .execute(&db)
            .await
            .unwrap();

        run_jobs(&db).await;

        assert_eq!(submit_jobs(&db).await, [("completed".to_owned(), 2)]);
        let calls = radarr.server.received_requests().await.unwrap();
        assert!(calls.is_empty(), "{calls:?}");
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
        for (tmdb_id, title) in [
            ("1", "Adrift Again"),
            ("2", "Brambles"),
            ("3", "Candlewick Row"),
        ] {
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
            (vec!["Adrift Again"], vec!["Candlewick Row", "Brambles"])
        );
    }

    #[database_test]
    async fn lists_the_unseen_requests_first(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let adrift_again =
            support::create_content(&db, ContentType::Movie, "1", "Adrift Again", None).await;
        request(&db, &user, adrift_again).await;
        requests::mark_content_requests_seen(&support::app_context(&db).await, user.id)
            .await
            .unwrap();
        let brambles =
            support::create_content(&db, ContentType::Movie, "2", "Brambles", None).await;
        request(&db, &user, brambles).await;

        let my_requests = list(&db, &user).await;

        let unseen: Vec<_> = my_requests
            .on_the_way
            .iter()
            .map(|request| (request.content.title.as_str(), request.is_unseen))
            .collect();
        assert_eq!(unseen, [("Brambles", true), ("Adrift Again", false)]);
    }

    #[database_test]
    async fn no_request_is_unseen_once_the_user_saw_them(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let content_id = create_adelie(&db).await;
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
        let content_id = create_adelie(&db).await;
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
        let content_id = create_cinder_cove(&db).await;
        let episodes = support::add_episodes(
            &db,
            content_id,
            &[(1, 1, ""), (1, 2, ""), (1, 3, ""), (1, 4, ""), (1, 5, "")],
        )
        .await;
        for (media_id, release_date) in episodes.iter().zip([
            Some("2017-03-07"),
            Some("2017-03-14"),
            Some("2017-03-21"),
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
