use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club::domain::contents::{ContentType, MediaType};
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn returns_what_tells_the_versions_apart(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let movie =
        support::create_content(&db, ContentType::Movie, "9000001", "Example Movie", None).await;
    let media_id = support::media_ids(&db, movie).await[0];
    let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
    let in_720p =
        support::create_media_file(&db, source_id, "Example Movie/Example Movie - 720p.mkv").await;
    support::create_tracks(&db, in_720p, 720, &["fr"], &[]).await;
    let in_4k =
        support::create_media_file(&db, source_id, "Example Movie/Example Movie - 4K.mkv").await;
    support::create_tracks(&db, in_4k, 2160, &["en", "fr", "en"], &[]).await;
    for media_file_id in [in_720p, in_4k] {
        support::hold_part(&db, media_file_id, media_id, 1).await;
    }
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser
        .get(&format!("/api/media/{media_id}/versions"))
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(
        response.body,
        json!([
            {
                "media_file_id": in_4k,
                "file_name": "Example Movie - 4K.mkv",
                "definition": "4k",
                "is_hdr": false,
                "size": 4_000_000_000_i64,
                "audio_languages": ["en", "fr"],
            },
            {
                "media_file_id": in_720p,
                "file_name": "Example Movie - 720p.mkv",
                "definition": "720p",
                "is_hdr": false,
                "size": 4_000_000_000_i64,
                "audio_languages": ["fr"],
            },
        ]),
    );
}

#[database_test]
async fn answers_not_found_for_a_media_without_a_video(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let movie =
        support::create_content(&db, ContentType::Movie, "9000001", "Example Movie", None).await;
    let missing = support::media_ids(&db, movie).await[0];
    let book =
        support::create_content(&db, ContentType::Book, "9000102", "Example Book", None).await;
    let ebook = support::media_ids(&db, book).await[0];
    let source_id = support::create_filesystem_source(&db, MediaType::Ebook).await;
    let ebook_file = support::create_ebook_file(&db, source_id, "Example Book.epub").await;
    support::hold_part(&db, ebook_file, ebook, 1).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    for media_id in [missing, ebook] {
        let response = browser
            .get(&format!("/api/media/{media_id}/versions"))
            .await;

        assert_eq!(response.status, StatusCode::NOT_FOUND, "{response:?}");
        assert_eq!(response.body["code"], "not_in_library");
    }
}

#[database_test]
async fn keeps_the_file_names_to_signed_in_users_of_its_own_origin(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let movie =
        support::create_content(&db, ContentType::Movie, "9000001", "Example Movie", None).await;
    let media_id = support::add_to_library(&db, movie).await;
    let path = format!("/api/media/{media_id}/versions");
    let mut browser = Client::new(&db).await;
    browser.set_header("origin", "https://example.com");

    let signed_out = browser.get(&path).await;
    browser.sign_in(&user).await;
    let from_another_origin = browser.get(&path).await;

    assert_eq!(
        signed_out.status,
        StatusCode::UNAUTHORIZED,
        "{signed_out:?}"
    );
    let allowed_origin = from_another_origin
        .headers
        .get("access-control-allow-origin");
    assert_eq!(allowed_origin, None);
}
