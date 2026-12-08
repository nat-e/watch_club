//! The downloads that Content Requests ask Radarr Sources for: `servarr::request_movie`, which adds
//! a Movie to Radarr, and `servarr::check_download`, which reads how far its download got.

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

async fn check_download(db: &Pool, source_id: SourceId) -> Option<DownloadState> {
    servarr::check_download(
        db,
        &support::encryption_key(),
        &support::http_client(),
        source_id,
        ServarrItemId::new(MOVIE_ID),
    )
    .await
    .unwrap()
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

mod check_download {
    use super::*;

    #[database_test]
    async fn is_downloaded_once_radarr_has_the_file(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_radarr_source(&db, &radarr).await;
        radarr.answer_movie(MOVIE_ID, true).await;

        let download = check_download(&db, source_id).await;

        assert_eq!(download, Some(DownloadState::Downloaded));
    }

    #[database_test]
    async fn is_downloading_with_how_much_is_done_and_refreshes_radarrs_downloads(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_radarr_source(&db, &radarr).await;
        radarr.answer_movie(MOVIE_ID, false).await;
        radarr
            .answer_queue(MOVIE_ID, vec![queue_entry("downloading", 480)])
            .await;
        radarr.accept_commands().await;

        let download = check_download(&db, source_id).await;

        assert_eq!(download, Some(DownloadState::Downloading { percent: 52 }));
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
        radarr.answer_movie(MOVIE_ID, false).await;
        radarr
            .answer_queue(
                MOVIE_ID,
                vec![
                    queue_entry("downloading", 100),
                    queue_entry("warning", 1000),
                ],
            )
            .await;

        let download = check_download(&db, source_id).await;

        assert_eq!(download, Some(DownloadState::NeedsAttention));
    }

    #[database_test]
    async fn needs_attention_when_radarr_cant_import_the_download(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_radarr_source(&db, &radarr).await;
        radarr.answer_movie(MOVIE_ID, false).await;
        radarr
            .answer_queue(
                MOVIE_ID,
                vec![json!({
                    "status": "completed",
                    "trackedDownloadStatus": "warning",
                    "size": 1000,
                    "sizeleft": 0,
                })],
            )
            .await;

        let download = check_download(&db, source_id).await;

        assert_eq!(download, Some(DownloadState::NeedsAttention));
    }

    #[database_test]
    async fn shows_nothing_without_a_file_or_a_download(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_radarr_source(&db, &radarr).await;
        radarr.answer_movie(MOVIE_ID, false).await;
        radarr.answer_queue(MOVIE_ID, vec![]).await;

        let download = check_download(&db, source_id).await;

        assert_eq!(download, None);
    }

    #[database_test]
    async fn shows_nothing_of_a_movie_radarr_deleted(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = FakeServarr::radarr().await;
        let source_id = support::create_radarr_source(&db, &radarr).await;

        let download = check_download(&db, source_id).await;

        assert_eq!(download, None);
    }
}
