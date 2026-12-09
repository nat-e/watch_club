//! The downloads that Content Requests ask Radarr Sources for: `servarr::request_movie`, which adds
//! a Movie to Radarr, and `servarr::check_downloads`, which reads how far their downloads got.

use std::collections::HashMap;

use serde_json::json;
use sqlx::PgPool;
use watch_club::{
    db::Pool,
    domain::{
        contents::metadata::TmdbId,
        sources::{
            SourceId,
            servarr::{self, DownloadState, ServarrItemId},
        },
    },
};
use watch_club_test_macros::database_test;

use crate::support::{
    self, FakeServarr,
    fake_servarr::{ROOT_FOLDER, queue_entry},
};

/// Amélie's TMDB ID
const TMDB_ID: u32 = 194;

/// Radarr's ID of the Movie
const MOVIE_ID: i32 = 7;

/// Radarr's ID of another Movie
const OTHER_MOVIE_ID: i32 = 8;

async fn request_movie(db: &Pool, source_id: SourceId) -> anyhow::Result<ServarrItemId> {
    servarr::request_movie(
        db,
        &support::encryption_key(),
        &support::http_client(),
        source_id,
        TmdbId::new(TMDB_ID),
        "Le Fabuleux Destin d'Amélie Poulain",
    )
    .await
}

/// Returns what the Source's Radarr shows of the downloads of the Movies of these Radarr IDs.
async fn check_downloads(
    db: &Pool,
    source_id: SourceId,
    movie_ids: &[i32],
) -> HashMap<ServarrItemId, DownloadState> {
    let item_ids: Vec<ServarrItemId> = movie_ids.iter().copied().map(ServarrItemId::new).collect();
    servarr::check_downloads(
        db,
        &support::encryption_key(),
        &support::http_client(),
        source_id,
        &item_ids,
    )
    .await
    .unwrap()
}

/// Returns the Download States, by Radarr ID of their Movie.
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
        let source_id = support::create_radarr_source(&db, &radarr).await;
        radarr.answer_movie_lookup(TMDB_ID, None).await;
        radarr.accept_new_movies(MOVIE_ID).await;

        let item_id = request_movie(&db, source_id).await.unwrap();

        assert_eq!(item_id, ServarrItemId::new(MOVIE_ID));
        assert_eq!(
            radarr.received_bodies("POST", "/api/v3/movie").await,
            [json!({
                "tmdbId": TMDB_ID,
                "title": "Le Fabuleux Destin d'Amélie Poulain",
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
        let source_id = support::create_radarr_source(&db, &radarr).await;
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
        let source_id = support::create_radarr_source(&db, &radarr).await;
        radarr.answer_movie_lookup(TMDB_ID, None).await;

        let result = request_movie(&db, source_id).await;

        assert!(result.is_err());
    }
}

mod check_downloads {
    use super::*;

    #[database_test]
    async fn is_downloaded_once_radarr_has_the_file_without_reading_the_queue(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_radarr_source(&db, &radarr).await;
        radarr.answer_movie_files(&[MOVIE_ID]).await;

        let downloads = check_downloads(&db, source_id, &[MOVIE_ID]).await;

        assert_eq!(downloads, states([(MOVIE_ID, DownloadState::Downloaded)]));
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
        let source_id = support::create_radarr_source(&db, &radarr).await;
        radarr.answer_movie_files(&[MOVIE_ID]).await;
        radarr
            .answer_queue(vec![
                queue_entry(OTHER_MOVIE_ID, "downloading", 480),
                // Another Movie's download, which nobody asked about
                queue_entry(9, "downloading", 100),
            ])
            .await;
        radarr.accept_commands().await;

        let downloads = check_downloads(&db, source_id, &[MOVIE_ID, OTHER_MOVIE_ID]).await;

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
        let source_id = support::create_radarr_source(&db, &radarr).await;
        let movie_ids: Vec<i32> = (1..=150).collect();
        radarr.answer_movie_files(&movie_ids).await;

        let downloads = check_downloads(&db, source_id, &movie_ids).await;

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
        let source_id = support::create_radarr_source(&db, &radarr).await;
        radarr.answer_movie_files(&[]).await;
        radarr
            .answer_queue(vec![
                queue_entry(MOVIE_ID, "downloading", 480),
                queue_entry(OTHER_MOVIE_ID, "downloading", 0),
            ])
            .await;
        radarr.accept_commands().await;

        let downloads = check_downloads(&db, source_id, &[MOVIE_ID, OTHER_MOVIE_ID]).await;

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
    async fn needs_attention_when_a_download_is_stuck(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_radarr_source(&db, &radarr).await;
        radarr.answer_movie_files(&[]).await;
        radarr
            .answer_queue(vec![
                queue_entry(MOVIE_ID, "downloading", 100),
                queue_entry(MOVIE_ID, "warning", 1000),
            ])
            .await;

        let downloads = check_downloads(&db, source_id, &[MOVIE_ID]).await;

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
    async fn needs_attention_when_radarr_cant_import_the_download(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_radarr_source(&db, &radarr).await;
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

        let downloads = check_downloads(&db, source_id, &[MOVIE_ID]).await;

        assert_eq!(
            downloads,
            states([(MOVIE_ID, DownloadState::NeedsAttention)])
        );
    }

    #[database_test]
    async fn shows_nothing_without_a_file_or_a_download(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_radarr_source(&db, &radarr).await;
        radarr.answer_movie_files(&[]).await;
        radarr
            .answer_queue(vec![json!({
                "status": "downloading", "size": 1000, "sizeleft": 0,
            })])
            .await;

        let downloads = check_downloads(&db, source_id, &[MOVIE_ID]).await;

        assert_eq!(downloads, states([]));
    }

    #[database_test]
    async fn fails_when_radarr_fails_to_list_the_files(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_radarr_source(&db, &radarr).await;

        let result = servarr::check_downloads(
            &db,
            &support::encryption_key(),
            &support::http_client(),
            source_id,
            &[ServarrItemId::new(MOVIE_ID)],
        )
        .await;

        assert!(result.is_err(), "{result:?}");
    }
}
