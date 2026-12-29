use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club::{
    db::Pool,
    domain::{
        contents::{ContentType, MediaId, MediaType},
        library::media_files::MediaFileId,
    },
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

/// Names the Part of the Media with this number, as Sportarr does.
async fn name_part(db: &Pool, media_id: MediaId, number: i32, name: &str) {
    sqlx::query!(
        "UPDATE media_parts SET name = $3 WHERE media_id = $1 AND number = $2",
        media_id as MediaId,
        number,
        name,
    )
    .execute(db)
    .await
    .unwrap();
}

/// Returns the names of the files listed, in order.
fn file_names(downloads: &Value) -> Vec<&str> {
    downloads
        .as_array()
        .unwrap()
        .iter()
        .map(|download| download["file_name"].as_str().unwrap())
        .collect()
}

#[database_test]
async fn lists_every_file_of_a_sports_event_with_its_parts(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let event = support::create_content(
        &db,
        ContentType::SportsEvent,
        "9000201",
        "Example Fight Night",
        None,
    )
    .await;
    let media_id = support::media_ids(&db, event).await[0];
    let source_id = support::create_filesystem_source(&db, MediaType::SportsEvent).await;
    let main_card = support::create_media_file(&db, source_id, "Fight Night/Main Card.mkv").await;
    support::create_tracks(&db, main_card, 2160, &["en", "fr", "en"], &[]).await;
    support::hold_part(&db, main_card, media_id, 2).await;
    let prelims = support::create_media_file(&db, source_id, "Fight Night/Prelims.mkv").await;
    support::create_tracks(&db, prelims, 720, &["en"], &[]).await;
    support::hold_part(&db, prelims, media_id, 1).await;
    name_part(&db, media_id, 1, "Prelims").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let mut response = browser
        .get(&format!("/api/media/{media_id}/downloads"))
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    for (index, media_file_id) in [prelims, main_card].into_iter().enumerate() {
        let url = response.body[index]["download_url"].take();
        let path = format!("/api/media-files/{media_file_id}/download?token=");
        assert!(url.as_str().unwrap().starts_with(&path), "{url}");
    }
    assert_eq!(
        response.body,
        json!([
            {
                "kind": "video",
                "media_file_id": prelims,
                "parts": [{ "number": 1, "name": "Prelims" }],
                "file_name": "Prelims.mkv",
                "definition": "720p",
                "is_hdr": false,
                "size": 4_000_000_000_i64,
                "audio_languages": ["en"],
                "download_url": null,
            },
            {
                "kind": "video",
                "media_file_id": main_card,
                "parts": [{ "number": 2, "name": null }],
                "file_name": "Main Card.mkv",
                "definition": "4k",
                "is_hdr": false,
                "size": 4_000_000_000_i64,
                "audio_languages": ["en", "fr"],
                "download_url": null,
            },
        ]),
    );
}

#[database_test]
async fn lists_the_best_copies_first_without_their_only_part(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let movie =
        support::create_content(&db, ContentType::Movie, "9000001", "Example Movie", None).await;
    let media_id = support::media_ids(&db, movie).await[0];
    let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
    for (path, height) in [
        ("720p.mkv", 720),
        ("1080p, older.mkv", 1080),
        ("1080p, newer.mkv", 1080),
        ("1080p, heavier.mkv", 1080),
        ("1080p, HDR.mkv", 1080),
        ("4K.mkv", 2160),
    ] {
        let media_file_id = support::create_media_file(&db, source_id, path).await;
        support::create_tracks(&db, media_file_id, height, &[], &[]).await;
        support::hold_part(&db, media_file_id, media_id, 1).await;
    }
    sqlx::query!("UPDATE media_files SET bit_rate = 9000000 WHERE path = '1080p, heavier.mkv'")
        .execute(&db)
        .await
        .unwrap();
    sqlx::query!(
        r#"
        UPDATE video_tracks
        SET hdr_format = 'hdr10'
        WHERE media_file_id = (SELECT id FROM media_files WHERE path = '1080p, HDR.mkv')
        "#
    )
    .execute(&db)
    .await
    .unwrap();
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser
        .get(&format!("/api/media/{media_id}/downloads"))
        .await;

    assert_eq!(
        file_names(&response.body),
        [
            "4K.mkv",
            "1080p, HDR.mkv",
            "1080p, heavier.mkv",
            "1080p, older.mkv",
            "1080p, newer.mkv",
            "720p.mkv",
        ],
    );
    for download in response.body.as_array().unwrap() {
        assert_eq!(download["parts"], json!([]));
    }
}

#[database_test]
async fn lists_the_ebooks_of_a_book_by_format_and_size(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let book =
        support::create_content(&db, ContentType::Book, "9000102", "Example Book", None).await;
    let media_id = support::media_ids(&db, book).await[0];
    let source_id = support::create_filesystem_source(&db, MediaType::Ebook).await;
    let epub = support::create_ebook_file(&db, source_id, "Ada Example/Example Book.epub").await;
    let pdf = support::create_ebook_file(&db, source_id, "Ada Example/Example Book.pdf").await;
    for media_file_id in [epub, pdf] {
        support::hold_part(&db, media_file_id, media_id, 1).await;
    }
    sqlx::query!(
        "UPDATE media_files SET format = 'pdf', size = 25000000 WHERE id = $1",
        pdf as MediaFileId,
    )
    .execute(&db)
    .await
    .unwrap();
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let mut response = browser
        .get(&format!("/api/media/{media_id}/downloads"))
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    for (index, media_file_id) in [epub, pdf].into_iter().enumerate() {
        let url = response.body[index]["download_url"].take();
        let path = format!("/api/media-files/{media_file_id}/download?token=");
        assert!(url.as_str().unwrap().starts_with(&path), "{url}");
    }
    assert_eq!(
        response.body,
        json!([
            {
                "kind": "ebook",
                "media_file_id": epub,
                "parts": [],
                "file_name": "Example Book.epub",
                "format": "epub",
                "kindle_refusal": null,
                "size": 1_000_000,
                "download_url": null,
            },
            {
                "kind": "ebook",
                "media_file_id": pdf,
                "parts": [],
                "file_name": "Example Book.pdf",
                "format": "pdf",
                "kindle_refusal": null,
                "size": 25_000_000,
                "download_url": null,
            },
        ]),
    );
}

#[database_test]
async fn says_why_an_ebook_cannot_go_to_a_kindle(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let book =
        support::create_content(&db, ContentType::Book, "9000102", "Example Book", None).await;
    let media_id = support::media_ids(&db, book).await[0];
    let source_id = support::create_filesystem_source(&db, MediaType::Ebook).await;
    for (path, format, size) in [
        ("1.epub", "epub", 50_000_000),
        ("2.epub", "epub", 50_000_001),
        ("3.azw3", "azw3", 1_000_000),
    ] {
        let media_file_id = support::create_ebook_file(&db, source_id, path).await;
        support::hold_part(&db, media_file_id, media_id, 1).await;
        sqlx::query!(
            "UPDATE media_files SET format = $2, size = $3 WHERE id = $1",
            media_file_id as MediaFileId,
            format,
            size,
        )
        .execute(&db)
        .await
        .unwrap();
    }
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser
        .get(&format!("/api/media/{media_id}/downloads"))
        .await;

    let refusals: Vec<&Value> = response
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|download| &download["kindle_refusal"])
        .collect();
    assert_eq!(
        refusals,
        [
            &Value::Null,
            &json!("too_large"),
            &json!("unsupported_format")
        ],
    );
}

#[database_test]
async fn answers_not_found_for_a_media_without_a_file(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let movie =
        support::create_content(&db, ContentType::Movie, "9000001", "Example Movie", None).await;
    let media_id = support::media_ids(&db, movie).await[0];
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser
        .get(&format!("/api/media/{media_id}/downloads"))
        .await;

    assert_eq!(response.status, StatusCode::NOT_FOUND, "{response:?}");
    assert_eq!(response.body["code"], "not_in_library");
}

#[database_test]
async fn keeps_the_files_to_signed_in_users(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let movie =
        support::create_content(&db, ContentType::Movie, "9000001", "Example Movie", None).await;
    let media_id = support::add_to_library(&db, movie).await;

    let response = Client::new(&db)
        .await
        .get(&format!("/api/media/{media_id}/downloads"))
        .await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{response:?}");
}
