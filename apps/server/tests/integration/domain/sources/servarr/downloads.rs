//! The downloads that Content Requests ask Radarr, Sonarr and Chaptarr Sources for, through
//! `ServarrApp`: `request_download`, which adds a Movie to Radarr, a TV Show to Sonarr or a Book to
//! Chaptarr, and `check_downloads`, which reads how far their downloads got, with their files.

use std::collections::HashMap;

use serde_json::json;
use sqlx::PgPool;
use watch_club::{
    db::Pool,
    domain::{
        contents::{
            ExternalContentId,
            metadata::{HardcoverId, TmdbId},
        },
        sources::{
            SourceId,
            servarr::{DownloadState, RequestedDownloads, ServarrApp, ServarrItemId},
        },
    },
};
use watch_club_test_macros::database_test;

use crate::support::{
    self, FakeServarr,
    fake_servarr::{self, ROOT_FOLDER, book_queue_entry, looked_up_book, queue_entry},
};

/// Returns the app of the Source with this ID.
async fn connect(db: &Pool, source_id: SourceId) -> ServarrApp {
    ServarrApp::connect(
        db,
        &support::encryption_key(),
        &support::http_client(),
        source_id,
    )
    .await
    .unwrap()
}

/// Adélie's TMDB ID
const TMDB_ID: u32 = 9_000_001;

/// Radarr's ID of the Movie
const MOVIE_ID: i32 = 7;

/// Radarr's ID of another Movie
const OTHER_MOVIE_ID: i32 = 8;

async fn request_movie(db: &Pool, source_id: SourceId) -> anyhow::Result<ServarrItemId> {
    connect(db, source_id)
        .await
        .request_download(
            &ExternalContentId::Movie(TmdbId::new(TMDB_ID)),
            "Le Phare d'Adélie Marchand",
        )
        .await
}

/// Returns what the Source's app shows of the downloads of the Content of these app IDs, with the
/// files it has of them.
async fn check_downloads(db: &Pool, source_id: SourceId, item_ids: &[i32]) -> RequestedDownloads {
    let item_ids: Vec<ServarrItemId> = item_ids.iter().copied().map(ServarrItemId::new).collect();
    connect(db, source_id)
        .await
        .check_downloads(&item_ids)
        .await
        .unwrap()
}

/// Returns what the Source's app shows of the downloads of the Content of these app IDs.
async fn read_download_states(
    db: &Pool,
    source_id: SourceId,
    item_ids: &[i32],
) -> HashMap<ServarrItemId, DownloadState> {
    check_downloads(db, source_id, item_ids).await.states
}

/// Returns the paths of the files, in order.
fn paths(downloads: &RequestedDownloads) -> Vec<&str> {
    downloads
        .candidates
        .iter()
        .map(|candidate| candidate.candidate.path.as_str())
        .collect()
}

/// Returns the Download States, by the app's ID of their Content.
fn states<const N: usize>(
    states: [(i32, DownloadState); N],
) -> HashMap<ServarrItemId, DownloadState> {
    states
        .into_iter()
        .map(|(movie_id, state)| (ServarrItemId::new(movie_id), state))
        .collect()
}

mod request_movie {
    use super::*;

    #[database_test]
    async fn adds_the_movie_in_the_sources_profile_and_folder_and_searches_for_it(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_app_source(&db, &radarr).await;
        radarr.answer_movie_lookup(TMDB_ID, None).await;
        radarr.accept_new_movies(MOVIE_ID).await;

        let item_id = request_movie(&db, source_id).await.unwrap();

        assert_eq!(item_id, ServarrItemId::new(MOVIE_ID));
        assert_eq!(
            radarr.received_bodies("POST", "/api/v3/movie").await,
            [json!({
                "tmdbId": TMDB_ID,
                "title": "Le Phare d'Adélie Marchand",
                "qualityProfileId": 4,
                "rootFolderPath": ROOT_FOLDER,
                "minimumAvailability": "announced",
                "monitored": true,
                "addOptions": { "searchForMovie": true, "monitor": "movieOnly" },
            })]
        );
    }

    #[database_test]
    async fn keeps_the_movie_radarr_has(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_app_source(&db, &radarr).await;
        radarr.answer_movie_lookup(TMDB_ID, Some(MOVIE_ID)).await;

        let item_id = request_movie(&db, source_id).await.unwrap();

        assert_eq!(item_id, ServarrItemId::new(MOVIE_ID));
        assert_eq!(
            radarr.received_bodies("POST", "/api/v3/movie").await,
            Vec::<serde_json::Value>::new()
        );
    }

    #[database_test]
    async fn fails_when_radarr_refuses_the_movie(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_app_source(&db, &radarr).await;
        radarr.answer_movie_lookup(TMDB_ID, None).await;

        let result = request_movie(&db, source_id).await;

        assert!(result.is_err());
    }

    #[database_test]
    async fn refuses_content_radarr_doesnt_download(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_app_source(&db, &radarr).await;

        let result = connect(&db, source_id)
            .await
            .request_download(
                &ExternalContentId::Book(HardcoverId::new(HARDCOVER_ID)),
                "Frankenstein",
            )
            .await;

        assert!(result.is_err());
        assert_eq!(radarr.server.received_requests().await.unwrap().len(), 0);
    }
}

mod check_radarrs_downloads {
    use super::*;

    #[database_test]
    async fn is_downloaded_once_radarr_has_the_file_with_the_file_without_reading_the_queue(
        db: PgPool,
    ) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_app_source(&db, &radarr).await;
        radarr.answer_movie_files(&[MOVIE_ID]).await;
        radarr
            .answer_movie(fake_servarr::movie(
                MOVIE_ID,
                TMDB_ID,
                "Adélie",
                2003,
                "Adélie (2003)/Adélie (2003).mkv",
            ))
            .await;

        let downloads = check_downloads(&db, source_id, &[MOVIE_ID]).await;

        assert_eq!(
            downloads.states,
            states([(MOVIE_ID, DownloadState::Downloaded)])
        );
        assert_eq!(paths(&downloads), ["Adélie (2003)/Adélie (2003).mkv"]);
        assert_eq!(
            radarr
                .received_queries("GET", "/api/v3/queue/details")
                .await,
            Vec::<String>::new()
        );
    }

    #[database_test]
    async fn asks_radarr_about_every_movie_at_once(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_app_source(&db, &radarr).await;
        radarr.answer_movie_files(&[MOVIE_ID]).await;
        radarr
            .answer_movie(fake_servarr::movie(
                MOVIE_ID,
                TMDB_ID,
                "Adélie",
                2003,
                "Adélie.mkv",
            ))
            .await;
        radarr
            .answer_queue(vec![
                queue_entry(OTHER_MOVIE_ID, "downloading", 480),
                // Another Movie's download, which nobody asked about
                queue_entry(9, "downloading", 100),
            ])
            .await;
        radarr.accept_commands().await;

        let downloads = read_download_states(&db, source_id, &[MOVIE_ID, OTHER_MOVIE_ID]).await;

        assert_eq!(
            downloads,
            states([
                (MOVIE_ID, DownloadState::Downloaded),
                (OTHER_MOVIE_ID, DownloadState::Downloading { percent: 52 }),
            ])
        );
        assert_eq!(
            radarr.received_queries("GET", "/api/v3/moviefile").await,
            [format!("movieId={MOVIE_ID}&movieId={OTHER_MOVIE_ID}")]
        );
        assert_eq!(
            radarr
                .received_queries("GET", "/api/v3/queue/details")
                .await,
            [String::new()]
        );
    }

    #[database_test]
    async fn asks_for_the_files_of_100_movies_at_most_per_call(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_app_source(&db, &radarr).await;
        let movie_ids: Vec<i32> = (1..=150).collect();
        radarr.answer_movie_files(&movie_ids).await;
        for &movie_id in &movie_ids {
            radarr
                .answer_movie(fake_servarr::movie(movie_id, TMDB_ID, "", 2003, "file.mkv"))
                .await;
        }

        let downloads = read_download_states(&db, source_id, &movie_ids).await;

        assert_eq!(downloads.len(), 150);
        let asked: Vec<usize> = radarr
            .received_queries("GET", "/api/v3/moviefile")
            .await
            .iter()
            .map(|query| query.split('&').count())
            .collect();
        assert_eq!(asked, [100, 50]);
    }

    #[database_test]
    async fn is_downloading_with_how_much_is_done_and_refreshes_radarrs_downloads_once(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_app_source(&db, &radarr).await;
        radarr.answer_movie_files(&[]).await;
        radarr
            .answer_queue(vec![
                queue_entry(MOVIE_ID, "downloading", 480),
                queue_entry(OTHER_MOVIE_ID, "downloading", 0),
            ])
            .await;
        radarr.accept_commands().await;

        let downloads = read_download_states(&db, source_id, &[MOVIE_ID, OTHER_MOVIE_ID]).await;

        assert_eq!(
            downloads,
            states([
                (MOVIE_ID, DownloadState::Downloading { percent: 52 }),
                (OTHER_MOVIE_ID, DownloadState::Downloading { percent: 100 }),
            ])
        );
        assert_eq!(
            radarr.received_bodies("POST", "/api/v3/command").await,
            [json!({ "name": "RefreshMonitoredDownloads" })]
        );
    }

    #[database_test]
    async fn needs_attention_when_each_download_is_stuck(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_app_source(&db, &radarr).await;
        radarr.answer_movie_files(&[]).await;
        radarr
            .answer_queue(vec![
                queue_entry(MOVIE_ID, "failed", 100),
                queue_entry(MOVIE_ID, "warning", 1000),
            ])
            .await;

        let downloads = read_download_states(&db, source_id, &[MOVIE_ID]).await;

        assert_eq!(
            downloads,
            states([(MOVIE_ID, DownloadState::NeedsAttention)])
        );
        assert_eq!(
            radarr.received_bodies("POST", "/api/v3/command").await,
            Vec::<serde_json::Value>::new()
        );
    }

    #[database_test]
    async fn is_downloading_while_a_download_goes_on_beside_a_stuck_one(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_app_source(&db, &radarr).await;
        radarr.answer_movie_files(&[]).await;
        radarr
            .answer_queue(vec![
                queue_entry(MOVIE_ID, "warning", 100),
                queue_entry(MOVIE_ID, "downloading", 700),
                queue_entry(MOVIE_ID, "downloading", 400),
            ])
            .await;
        radarr.accept_commands().await;

        let downloads = read_download_states(&db, source_id, &[MOVIE_ID]).await;

        assert_eq!(
            downloads,
            states([(MOVIE_ID, DownloadState::Downloading { percent: 60 })])
        );
    }

    #[database_test]
    async fn needs_attention_when_radarr_cant_import_the_download(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_app_source(&db, &radarr).await;
        radarr.answer_movie_files(&[]).await;
        radarr
            .answer_queue(vec![json!({
                "movieId": MOVIE_ID,
                "status": "completed",
                "trackedDownloadStatus": "warning",
                "size": 1000,
                "sizeleft": 0,
            })])
            .await;

        let downloads = read_download_states(&db, source_id, &[MOVIE_ID]).await;

        assert_eq!(
            downloads,
            states([(MOVIE_ID, DownloadState::NeedsAttention)])
        );
    }

    #[database_test]
    async fn shows_nothing_without_a_file_or_a_download(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_app_source(&db, &radarr).await;
        radarr
            .answer_movie(fake_servarr::movie_without_file(MOVIE_ID))
            .await;
        radarr.answer_movie_files(&[]).await;
        radarr
            .answer_queue(vec![json!({
                "status": "downloading", "size": 1000, "sizeleft": 0,
            })])
            .await;

        let downloads = read_download_states(&db, source_id, &[MOVIE_ID]).await;

        assert_eq!(downloads, states([]));
    }

    #[database_test]
    async fn is_deleted_once_radarr_has_no_such_movie_even_when_it_listed_its_file(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_app_source(&db, &radarr).await;
        radarr.answer_movie_files(&[MOVIE_ID]).await;
        radarr.answer_queue(vec![]).await;

        let downloads = check_downloads(&db, source_id, &[MOVIE_ID, OTHER_MOVIE_ID]).await;

        assert_eq!(
            downloads.states,
            states([
                (MOVIE_ID, DownloadState::Deleted),
                (OTHER_MOVIE_ID, DownloadState::Deleted),
            ])
        );
        assert_eq!(paths(&downloads), Vec::<&str>::new());
    }

    #[database_test]
    async fn shows_nothing_of_a_movie_radarr_has_after_it_first_answered_404(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_app_source(&db, &radarr).await;
        radarr.answer_movie_files(&[]).await;
        radarr.answer_queue(vec![]).await;
        radarr.miss_movie_once(MOVIE_ID).await;
        radarr
            .answer_movie(fake_servarr::movie_without_file(MOVIE_ID))
            .await;

        let downloads = read_download_states(&db, source_id, &[MOVIE_ID]).await;

        assert_eq!(downloads, states([]));
    }

    #[database_test]
    async fn fails_when_radarr_fails_to_list_the_files(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_app_source(&db, &radarr).await;

        let result = connect(&db, source_id)
            .await
            .check_downloads(&[ServarrItemId::new(MOVIE_ID)])
            .await;

        assert!(result.is_err(), "{result:?}");
    }
}

/// Frankenstein's Hardcover ID, which Hardcover's search finds
const HARDCOVER_ID: i32 = 28722;

/// Another of Frankenstein's Hardcover IDs, which Chaptarr names its Book by
const CHAPTARR_HARDCOVER_ID: i32 = 23293;

/// Chaptarr's ID of Frankenstein
const BOOK_ID: i32 = 4333;

/// Asks the Chaptarr Source with this ID to download Frankenstein.
async fn request_frankenstein(db: &Pool, source_id: SourceId) -> anyhow::Result<ServarrItemId> {
    connect(db, source_id)
        .await
        .request_download(
            &ExternalContentId::Book(HardcoverId::new(HARDCOVER_ID)),
            "Frankenstein",
        )
        .await
}

mod request_book {
    use super::*;

    #[database_test]
    async fn adds_the_book_with_its_authors_settings_and_searches_for_it(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let chaptarr = FakeServarr::chaptarr().await;
        let source_id = support::create_app_source(&db, &chaptarr).await;
        chaptarr
            .answer_book_lookup(
                HARDCOVER_ID,
                Some(looked_up_book(
                    "Frankenstein",
                    CHAPTARR_HARDCOVER_ID,
                    None,
                    false,
                )),
            )
            .await;
        chaptarr.accept_new_books(BOOK_ID).await;

        let item_id = request_frankenstein(&db, source_id).await.unwrap();

        assert_eq!(item_id, ServarrItemId::new(BOOK_ID));
        let added = chaptarr.received_bodies("POST", "/ebook/api/v1/book").await;
        assert_eq!(added.len(), 1);
        assert_eq!(
            added[0]["foreignBookId"],
            json!(CHAPTARR_HARDCOVER_ID.to_string())
        );
        assert_eq!(added[0]["monitored"], json!(true));
        assert_eq!(added[0]["addOptions"]["searchForNewBook"], json!(true));
        assert_eq!(
            added[0]["author"],
            json!({
                "authorName": "Mary Wollstonecraft Shelley",
                "foreignAuthorId": "159937",
                "monitored": true,
                "qualityProfileId": 4,
                "metadataProfileId": 2,
                "rootFolderPath": ROOT_FOLDER,
            })
        );
    }

    #[database_test]
    async fn keeps_the_ebook_chaptarr_has_a_file_of(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let chaptarr = FakeServarr::chaptarr().await;
        let source_id = support::create_app_source(&db, &chaptarr).await;
        chaptarr
            .answer_book_lookup(
                HARDCOVER_ID,
                Some(looked_up_book(
                    "Frankenstein",
                    CHAPTARR_HARDCOVER_ID,
                    Some(BOOK_ID),
                    true,
                )),
            )
            .await;

        let item_id = request_frankenstein(&db, source_id).await.unwrap();

        assert_eq!(item_id, ServarrItemId::new(BOOK_ID));
        let calls = chaptarr.server.received_requests().await.unwrap();
        assert!(
            calls.iter().all(|call| call.method.as_str() == "GET"),
            "{calls:?}"
        );
    }

    #[database_test]
    async fn monitors_and_searches_the_book_chaptarr_lists_without_a_file(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let chaptarr = FakeServarr::chaptarr().await;
        let source_id = support::create_app_source(&db, &chaptarr).await;
        chaptarr
            .answer_book_lookup(
                HARDCOVER_ID,
                Some(looked_up_book(
                    "Frankenstein",
                    CHAPTARR_HARDCOVER_ID,
                    Some(BOOK_ID),
                    false,
                )),
            )
            .await;
        chaptarr.accept_book_updates().await;
        chaptarr.accept_commands().await;

        let item_id = request_frankenstein(&db, source_id).await.unwrap();

        assert_eq!(item_id, ServarrItemId::new(BOOK_ID));
        let updates = chaptarr
            .received_bodies("PUT", &format!("/ebook/api/v1/book/{BOOK_ID}"))
            .await;
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0]["monitored"], json!(true));
        assert_eq!(
            chaptarr
                .received_bodies("POST", "/ebook/api/v1/command")
                .await,
            [json!({ "name": "BookSearch", "bookIds": [BOOK_ID] })]
        );
        assert_eq!(
            chaptarr.received_bodies("POST", "/ebook/api/v1/book").await,
            Vec::<serde_json::Value>::new()
        );
    }

    #[database_test]
    async fn fails_while_chaptarr_prepares_the_author(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let chaptarr = FakeServarr::chaptarr().await;
        let source_id = support::create_app_source(&db, &chaptarr).await;
        chaptarr
            .answer_book_lookup(
                HARDCOVER_ID,
                Some(looked_up_book(
                    "Frankenstein",
                    CHAPTARR_HARDCOVER_ID,
                    None,
                    false,
                )),
            )
            .await;
        chaptarr.prepare_new_authors().await;

        let result = request_frankenstein(&db, source_id).await;

        assert!(result.is_err(), "{result:?}");
    }

    #[database_test]
    async fn fails_when_chaptarr_doesnt_know_the_book(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let chaptarr = FakeServarr::chaptarr().await;
        let source_id = support::create_app_source(&db, &chaptarr).await;
        chaptarr.answer_book_lookup(HARDCOVER_ID, None).await;

        let result = request_frankenstein(&db, source_id).await;

        assert!(result.is_err(), "{result:?}");
    }
}

mod check_chaptarrs_downloads {
    use super::*;
    use crate::support::fake_servarr::{author, book, book_file};

    #[database_test]
    async fn is_downloaded_once_chaptarr_has_a_file_with_it_else_what_its_queue_shows(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let chaptarr = FakeServarr::chaptarr().await;
        let source_id = support::create_app_source(&db, &chaptarr).await;
        chaptarr
            .answer_ebooks(
                vec![author(1, "Mary Shelley", 1)],
                vec![
                    book(BOOK_ID, 1, "Frankenstein", None),
                    book(8, 1, "Mathilda", None),
                    book(9, 1, "Valperga", None),
                    book(10, 1, "The Last Man", None),
                ],
                vec![book_file(
                    BOOK_ID,
                    1,
                    "Mary Shelley/Frankenstein/Frankenstein.epub",
                )],
            )
            .await;
        chaptarr
            .answer_queue(vec![
                book_queue_entry(8, "downloading", 600),
                book_queue_entry(9, "warning", 1000),
            ])
            .await;
        chaptarr.accept_commands().await;

        let downloads = check_downloads(&db, source_id, &[BOOK_ID, 8, 9, 10]).await;

        assert_eq!(
            downloads.states,
            states([
                (BOOK_ID, DownloadState::Downloaded),
                (8, DownloadState::Downloading { percent: 40 }),
                (9, DownloadState::NeedsAttention),
            ])
        );
        assert_eq!(
            paths(&downloads),
            ["Mary Shelley/Frankenstein/Frankenstein.epub"]
        );
        assert_eq!(
            chaptarr
                .received_queries("GET", "/ebook/api/v1/bookfile")
                .await,
            [format!("bookId={BOOK_ID}&bookId=8&bookId=9&bookId=10")]
        );
        assert_eq!(
            chaptarr
                .received_bodies("POST", "/ebook/api/v1/command")
                .await,
            [json!({ "name": "RefreshMonitoredDownloads" })]
        );
    }

    #[database_test]
    async fn finds_the_deleted_books_and_still_checks_the_others(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let chaptarr = FakeServarr::chaptarr().await;
        let source_id = support::create_app_source(&db, &chaptarr).await;
        chaptarr
            .answer_ebooks(
                vec![author(1, "Mary Shelley", 1)],
                vec![
                    book(BOOK_ID, 1, "Frankenstein", None),
                    book(8, 1, "Mathilda", None),
                ],
                vec![book_file(BOOK_ID, 1, "Mary Shelley/Frankenstein.epub")],
            )
            .await;
        chaptarr
            .answer_queue(vec![book_queue_entry(8, "downloading", 600)])
            .await;

        let downloads = check_downloads(&db, source_id, &[BOOK_ID, 8, 9]).await;

        assert_eq!(
            downloads.states,
            states([
                (BOOK_ID, DownloadState::Downloaded),
                (8, DownloadState::Downloading { percent: 40 }),
                (9, DownloadState::Deleted),
            ])
        );
        assert_eq!(paths(&downloads), ["Mary Shelley/Frankenstein.epub"]);
    }

    #[database_test]
    async fn finds_every_book_deleted(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let chaptarr = FakeServarr::chaptarr().await;
        let source_id = support::create_app_source(&db, &chaptarr).await;
        chaptarr.answer_ebooks(vec![], vec![], vec![]).await;

        let downloads = read_download_states(&db, source_id, &[8, 9]).await;

        assert_eq!(
            downloads,
            states([(8, DownloadState::Deleted), (9, DownloadState::Deleted)])
        );
    }

    #[database_test]
    async fn fails_at_once_when_chaptarr_finds_no_files_of_books_it_has(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let chaptarr = FakeServarr::chaptarr().await;
        let source_id = support::create_app_source(&db, &chaptarr).await;
        chaptarr.miss_book_files_once().await;
        chaptarr
            .answer_ebooks(
                vec![author(1, "Mary Shelley", 1)],
                vec![book(BOOK_ID, 1, "Frankenstein", None)],
                vec![],
            )
            .await;

        let result = connect(&db, source_id)
            .await
            .check_downloads(&[ServarrItemId::new(BOOK_ID)])
            .await;

        assert!(result.is_err(), "{result:?}");
    }
}

/// Cinder Cove's TMDB ID
const CINDER_COVE_TMDB_ID: u32 = 9_000_002;

/// Sonarr's ID of Cinder Cove
const SERIES_ID: i32 = 3;

/// Asks the Sonarr Source with this ID to download Cinder Cove.
async fn request_cinder_cove(db: &Pool, source_id: SourceId) -> anyhow::Result<ServarrItemId> {
    connect(db, source_id)
        .await
        .request_download(
            &ExternalContentId::TvShow(TmdbId::new(CINDER_COVE_TMDB_ID)),
            "Cinder Cove",
        )
        .await
}

mod request_tv_show {
    use super::*;
    use crate::support::fake_servarr::CINDER_COVE_TVDB_ID;

    #[database_test]
    async fn adds_the_whole_series_in_the_sources_profile_and_folder_and_searches_for_it(
        db: PgPool,
    ) {
        let db = watch_club::db::instrument(db);
        let sonarr = FakeServarr::sonarr().await;
        let source_id = support::create_app_source(&db, &sonarr).await;
        sonarr.answer_series_lookup(CINDER_COVE_TMDB_ID, None).await;
        sonarr.accept_new_series(SERIES_ID).await;

        let item_id = request_cinder_cove(&db, source_id).await.unwrap();

        assert_eq!(item_id, ServarrItemId::new(SERIES_ID));
        assert_eq!(
            sonarr.received_bodies("POST", "/api/v3/series").await,
            [json!({
                "tvdbId": CINDER_COVE_TVDB_ID,
                "title": "Cinder Cove",
                "qualityProfileId": 4,
                "rootFolderPath": ROOT_FOLDER,
                "monitored": true,
                "seasonFolder": true,
                "monitorNewItems": "all",
                "addOptions": { "monitor": "all", "searchForMissingEpisodes": true },
            })]
        );
    }

    #[database_test]
    async fn keeps_the_series_sonarr_has(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let sonarr = FakeServarr::sonarr().await;
        let source_id = support::create_app_source(&db, &sonarr).await;
        sonarr
            .answer_series_lookup(CINDER_COVE_TMDB_ID, Some(SERIES_ID))
            .await;

        let item_id = request_cinder_cove(&db, source_id).await.unwrap();

        assert_eq!(item_id, ServarrItemId::new(SERIES_ID));
        let calls = sonarr.server.received_requests().await.unwrap();
        assert!(
            calls.iter().all(|call| call.method.as_str() == "GET"),
            "{calls:?}"
        );
    }

    #[database_test]
    async fn fails_when_sonarr_doesnt_know_the_tv_show(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let sonarr = FakeServarr::sonarr().await;
        let source_id = support::create_app_source(&db, &sonarr).await;
        sonarr
            .answer_series_lookup_with(CINDER_COVE_TMDB_ID, vec![])
            .await;

        let result = request_cinder_cove(&db, source_id).await;

        assert!(result.is_err(), "{result:?}");
    }
}

mod check_sonarrs_downloads {
    use super::*;
    use crate::support::fake_servarr::{episode, episode_id, episode_queue_entry, series};

    /// Has the Sonarr show Cinder Cove, with these episodes.
    async fn answer_cinder_cove(sonarr: &FakeServarr, episodes: Vec<serde_json::Value>) {
        sonarr
            .answer_one_series(series(SERIES_ID, CINDER_COVE_TMDB_ID, "Cinder Cove"))
            .await;
        sonarr.answer_episodes(SERIES_ID, episodes).await;
    }

    #[database_test]
    async fn is_downloaded_once_sonarr_has_every_aired_episode_it_monitors_with_their_files(
        db: PgPool,
    ) {
        let db = watch_club::db::instrument(db);
        let sonarr = FakeServarr::sonarr().await;
        let source_id = support::create_app_source(&db, &sonarr).await;
        let mut unmonitored = episode(1, 3, "Rise Early, O Tide", None);
        unmonitored["monitored"] = json!(false);
        answer_cinder_cove(
            &sonarr,
            vec![
                episode(0, 1, "Behind the Scenes", None),
                episode(1, 1, "2:34:56", Some("Cinder Cove/S01E01.mkv")),
                episode(1, 2, "Keep the Lamps Lit", Some("Cinder Cove/S01E02.mkv")),
                unmonitored,
            ],
        )
        .await;

        let downloads = check_downloads(&db, source_id, &[SERIES_ID]).await;

        assert_eq!(
            downloads.states,
            states([(SERIES_ID, DownloadState::Downloaded)])
        );
        assert_eq!(
            paths(&downloads),
            ["Cinder Cove/S01E01.mkv", "Cinder Cove/S01E02.mkv"]
        );
        assert_eq!(
            sonarr
                .received_queries("GET", "/api/v3/queue/details")
                .await,
            Vec::<String>::new()
        );
    }

    #[database_test]
    async fn is_downloading_with_the_share_of_episodes_sonarr_has_or_downloads(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let sonarr = FakeServarr::sonarr().await;
        let source_id = support::create_app_source(&db, &sonarr).await;
        let mut episodes: Vec<_> = (1..=4)
            .map(|number| {
                episode(
                    1,
                    number,
                    "",
                    Some(&format!("Cinder Cove/S01E0{number}.mkv")),
                )
            })
            .collect();
        episodes.extend((5..=10).map(|number| episode(1, number, "", None)));
        answer_cinder_cove(&sonarr, episodes).await;
        // A season pack, half done, which Sonarr shows once per episode, and a stuck download of
        // one of them
        sonarr
            .answer_queue(vec![
                episode_queue_entry(episode_id(1, 5), "downloading", 500),
                episode_queue_entry(episode_id(1, 6), "downloading", 500),
                episode_queue_entry(episode_id(1, 6), "warning", 1000),
            ])
            .await;
        sonarr.accept_commands().await;

        let downloads = check_downloads(&db, source_id, &[SERIES_ID]).await;

        assert_eq!(
            downloads.states,
            states([(SERIES_ID, DownloadState::Downloading { percent: 50 })])
        );
        assert_eq!(downloads.candidates.len(), 4);
        assert_eq!(
            sonarr.received_bodies("POST", "/api/v3/command").await,
            [json!({ "name": "RefreshMonitoredDownloads" })]
        );
    }

    #[database_test]
    async fn brings_no_file_of_a_series_that_isnt_the_sources(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let sonarr = FakeServarr::sonarr().await;
        let source_id = support::create_app_source(&db, &sonarr).await;
        let mut elsewhere = series(SERIES_ID, CINDER_COVE_TMDB_ID, "Cinder Cove");
        elsewhere["qualityProfileId"] = json!(1);
        sonarr.answer_one_series(elsewhere).await;
        sonarr
            .answer_episodes(
                SERIES_ID,
                vec![episode(1, 1, "2:34:56", Some("Cinder Cove/S01E01.mkv"))],
            )
            .await;

        let downloads = check_downloads(&db, source_id, &[SERIES_ID]).await;

        assert_eq!(
            downloads.states,
            states([(SERIES_ID, DownloadState::Downloaded)])
        );
        assert_eq!(paths(&downloads), Vec::<&str>::new());
    }

    #[database_test]
    async fn is_deleted_once_sonarr_no_longer_has_the_series(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let sonarr = FakeServarr::sonarr().await;
        let source_id = support::create_app_source(&db, &sonarr).await;

        let downloads = read_download_states(&db, source_id, &[SERIES_ID]).await;

        assert_eq!(downloads, states([(SERIES_ID, DownloadState::Deleted)]));
    }
}
