use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use watch_club::domain::{
    accounts::preferences::{self, Locale, UserPreferences},
    contents::{ContentId, ContentType, MediaType},
    library::media_files::MediaFileId,
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn returns_a_page_of_media_files_in_the_administrators_locale(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let admin = support::create_instance_administrator(&db).await;
    preferences::save(
        &support::app_context(&db).await,
        admin.id,
        &UserPreferences::new(Locale::FrFr),
    )
    .await
    .unwrap();
    let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
    let adelie_id = support::create_content(
        &db,
        ContentType::Movie,
        "9000001",
        "Adélie",
        Some("2003-10-08"),
    )
    .await;
    sqlx::query!(
        r#"
        UPDATE content_localizations
        SET title = 'Le Phare d''Adélie Marchand'
        WHERE content_id = $1 AND locale = 'fr-FR'
        "#,
        adelie_id as ContentId,
    )
    .execute(&db)
    .await
    .unwrap();
    let adelie = support::media_ids(&db, adelie_id).await[0];
    let path = "Adélie (2003)/Adélie (2003).mkv";
    let media_file_id = support::create_media_file(&db, source_id, path).await;
    support::hold_part(&db, media_file_id, adelie, 1).await;
    sqlx::query!(
        r#"
        WITH subtitle_file AS (
            INSERT INTO subtitle_files (media_file_id, path, size, modified_at, changed_at)
            VALUES ($1, 'Adélie (2003)/Adélie (2003).en.srt', 1, now(), now())
            RETURNING id
        ),
        video AS (
            UPDATE video_tracks
            SET codec = 'hevc', profile = 'Main 10', level = 153, width = 3840, height = 1600,
                frame_rate = 23.976, bit_rate = 40000000, bit_depth = 10
            WHERE media_file_id = $1
        ),
        audio AS (
            INSERT INTO audio_tracks (
                media_file_id, stream_index, codec, language, title, channels, is_default,
                is_commentary, is_audio_description, corrected_language
            )
            VALUES ($1, 1, 'eac3', 'fr', 'Français', 6, true, false, false, 'fr-CA')
        )
        INSERT INTO text_tracks (
            media_file_id, subtitle_file_id, stream_index, codec, language, title, is_default,
            is_forced, is_sdh, corrected_is_sdh
        )
        SELECT $1, id, 0, 'subrip', 'en', 'en', false, false, false, true
        FROM subtitle_file
        "#,
        media_file_id as MediaFileId,
    )
    .execute(&db)
    .await
    .unwrap();
    let mut browser = Client::new(&db).await;
    browser.sign_in(&admin).await;

    let response = browser.get("/api/media-files").await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    let added_at = response.body["media_files"][0]["added_at"].clone();
    assert!(added_at.is_string(), "{added_at}");
    let audio_track_id = response.body["media_files"][0]["audio_tracks"][0]["id"].clone();
    assert!(audio_track_id.is_string(), "{audio_track_id}");
    let text_track_id = response.body["media_files"][0]["text_tracks"][0]["id"].clone();
    assert!(text_track_id.is_string(), "{text_track_id}");
    assert_eq!(
        response.body,
        json!({
            "media_files": [{
                "id": media_file_id,
                "source_id": source_id,
                "media_type": "movie",
                "path": path,
                "size": 4_000_000_000_i64,
                "format": "matroska,webm",
                "duration_seconds": 7200.0,
                "bit_rate": 4_444_444,
                "definition": "4k",
                "added_at": added_at,
                "content": {
                    "id": adelie_id,
                    "content_type": "movie",
                    "external_id": "9000001",
                    "title": "Le Phare d'Adélie Marchand",
                    "poster": null,
                    "release_date": "2003-10-08",
                },
                "parts": [{
                    "media_id": adelie,
                    "group_number": null,
                    "number_in_group": null,
                    "title": null,
                    "number": 1,
                    "name": null,
                }],
                "video_tracks": [{
                    "stream_index": 0,
                    "codec": "hevc",
                    "profile": "Main 10",
                    "level": 153,
                    "width": 3840,
                    "height": 1600,
                    "frame_rate": 23.976,
                    "bit_rate": 40_000_000,
                    "bit_depth": 10,
                    "hdr_format": null,
                    "is_default": true,
                }],
                "audio_tracks": [{
                    "id": audio_track_id,
                    "stream_index": 1,
                    "codec": "eac3",
                    "language": "fr-CA",
                    "title": "Français",
                    "channels": 6,
                    "is_default": true,
                    "is_commentary": false,
                    "is_audio_description": false,
                    "detected": {"language": "fr"},
                }],
                "text_tracks": [{
                    "id": text_track_id,
                    "stream_index": 0,
                    "codec": "subrip",
                    "language": "en",
                    "title": "en",
                    "is_default": false,
                    "is_forced": false,
                    "is_sdh": true,
                    "detected": {"language": "en", "is_forced": false, "is_sdh": false},
                    "subtitle_file_path": "Adélie (2003)/Adélie (2003).en.srt",
                }],
            }],
            "page": 1,
            "page_size": 20,
            "total_count": 1,
            "unmatched_count": 0,
        })
    );
}

#[database_test]
async fn takes_the_search_filters_sort_and_page(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = support::admin_browser(&db).await;
    let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
    let other = support::create_filesystem_source(&db, MediaType::Movie).await;
    for number in 1..=25 {
        support::create_media_file(&db, source_id, &format!("Wolf {number:02}.mkv")).await;
    }
    support::create_media_file(&db, source_id, "Adélie.mkv").await;
    support::create_media_file(&db, other, "Wolf 99.mkv").await;

    let response = browser
        .get(&format!(
            "/api/media-files?search=WOLF&source_id={source_id}&unmatched=true&sort=title&direction=descending&page=2"
        ))
        .await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    let paths: Vec<&str> = response.body["media_files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|media_file| media_file["path"].as_str().unwrap())
        .collect();
    assert_eq!(
        paths,
        [
            "Wolf 05.mkv",
            "Wolf 04.mkv",
            "Wolf 03.mkv",
            "Wolf 02.mkv",
            "Wolf 01.mkv"
        ]
    );
    assert_eq!(response.body["page"], 2);
    assert_eq!(response.body["total_count"], 25);
    assert_eq!(response.body["unmatched_count"], 25);
}

#[database_test]
async fn refuses_users_other_than_the_instance_administrator(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;

    let signed_out = browser.get("/api/media-files").await;
    browser.sign_in(&user).await;
    let signed_in = browser.get("/api/media-files").await;

    assert_eq!(signed_out.status, StatusCode::UNAUTHORIZED);
    assert_eq!(signed_in.status, StatusCode::FORBIDDEN);
}
