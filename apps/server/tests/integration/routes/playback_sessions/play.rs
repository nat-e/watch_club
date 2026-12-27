use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club::{
    db::Pool,
    domain::{
        contents::{ContentType, MediaType},
        library::media_files::MediaFileId,
        playback::MarkerKind,
    },
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

/// Saves a TV Show whose Episodes 1, then 2 and 3 in one file, are in the Library. Episode 4 is
/// released, but isn't. Returns both files.
async fn create_tv_show(db: &Pool) -> (MediaFileId, MediaFileId) {
    let tv_show =
        support::create_content(db, ContentType::TvShow, "9000004", "Example Show", None).await;
    let episodes = support::add_released_season(db, tv_show, 4).await;
    let source_id = support::create_filesystem_source(db, MediaType::TvShowEpisode).await;
    let first = support::create_media_file(db, source_id, "Example Show/S01E01.mkv").await;
    support::hold_part(db, first, episodes[0], 1).await;
    let second_and_third =
        support::create_media_file(db, source_id, "Example Show/S01E02-E03.mkv").await;
    support::hold_part(db, second_and_third, episodes[1], 1).await;
    support::hold_part(db, second_and_third, episodes[2], 1).await;
    (first, second_and_third)
}

/// Returns the season and the number of each Media, from JSON.
fn episode_numbers(media: &Value) -> Vec<(i64, i64)> {
    let number = |media: &Value, field: &str| media[field].as_i64().unwrap();
    media
        .as_array()
        .unwrap()
        .iter()
        .map(|media| {
            (
                number(media, "group_number"),
                number(media, "number_in_group"),
            )
        })
        .collect()
}

#[database_test]
async fn answers_with_the_screen_the_stream_and_the_files_around(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let (first, second_and_third) = create_tv_show(&db).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = support::play(&mut browser, support::PHONE, second_and_third).await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(response.body["screen_id"], support::PHONE);
    let playback = &response.body["playback"];
    assert_eq!(playback["media_file_id"], second_and_third.to_string());
    let stream_url = playback["stream_url"].as_str().unwrap();
    assert!(
        stream_url.starts_with(&format!(
            "/api/media-files/{second_and_third}/stream/main.m3u8?token="
        )),
        "{stream_url}",
    );
    assert_eq!(playback["content"]["title"], "Example Show");
    assert_eq!(playback["content"]["content_type"], "tv_show");
    assert_eq!(episode_numbers(&playback["media"]), [(1, 2), (1, 3)]);
    assert_eq!(playback["parts"], json!([]));
    assert_eq!(playback["start_seconds"], 0.0);
    assert_eq!(playback["previous"]["media_file_id"], first.to_string());
    assert_eq!(episode_numbers(&playback["previous"]["media"]), [(1, 1)]);
    // The next one isn't in the Library
    assert_eq!(playback["next"]["media_file_id"], Value::Null);
    assert_eq!(episode_numbers(&playback["next"]["media"]), [(1, 4)]);
    assert_eq!(playback["next"]["parts"], json!([]));
}

#[database_test]
async fn answers_with_the_markers_by_start(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let (first, second_and_third) = create_tv_show(&db).await;
    let markers = [
        (MarkerKind::Credits, 7000.0, 7200.0),
        (MarkerKind::Intro, 60.5, 120.0),
        (MarkerKind::Recap, 0.0, 60.5),
    ];
    support::create_markers(&db, first, &markers).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let with_markers = support::play(&mut browser, support::PHONE, first).await;
    let without = support::play(&mut browser, support::PHONE, second_and_third).await;

    assert_eq!(
        with_markers.body["playback"]["markers"],
        json!([
            {"kind": "recap", "start_seconds": 0.0, "end_seconds": 60.5},
            {"kind": "intro", "start_seconds": 60.5, "end_seconds": 120.0},
            {"kind": "credits", "start_seconds": 7000.0, "end_seconds": 7200.0},
        ])
    );
    assert_eq!(without.body["playback"]["markers"], json!([]));
}

#[database_test]
async fn starts_from_the_last_position_or_the_beginning_as_asked(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let (first, _) = create_tv_show(&db).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    support::play(&mut browser, support::PHONE, first).await;
    let position = json!({
        "screen_id": support::PHONE,
        "media_file_id": first,
        "position_seconds": 1800.5,
    });
    browser
        .put("/api/me/playback-session/position", position)
        .await;

    // The last position is still there after a move to the beginning
    for (start_from, start_seconds) in [
        ("last_position", 1800.5),
        ("beginning", 0.0),
        ("last_position", 1800.5),
    ] {
        let to_play = json!({
            "screen_id": support::PHONE,
            "media_file_id": first,
            "start_from": start_from,
        });
        let response = browser.put("/api/me/playback-session", to_play).await;

        assert_eq!(response.status, StatusCode::OK, "{response:?}");
        assert_eq!(
            response.body["playback"]["start_seconds"], start_seconds,
            "from {start_from}"
        );
    }
}

#[database_test]
async fn refuses_to_play_without_where_to_start(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let (first, _) = create_tv_show(&db).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let to_play = json!({ "screen_id": support::PHONE, "media_file_id": first });
    let response = browser.put("/api/me/playback-session", to_play).await;

    assert_eq!(response.status, StatusCode::BAD_REQUEST, "{response:?}");
    assert_eq!(response.body["code"], "invalid_request");
}

#[database_test]
async fn answers_not_found_for_a_file_that_cant_play(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let source_id = support::create_filesystem_source(&db, MediaType::Ebook).await;
    let book =
        support::create_content(&db, ContentType::Book, "9000102", "Example Book", None).await;
    let ebook = support::media_ids(&db, book).await[0];
    let ebook_file = support::create_ebook_file(&db, source_id, "Example Book.epub").await;
    support::hold_part(&db, ebook_file, ebook, 1).await;
    let unmatched = support::create_media_file(&db, source_id, "Unknown.mkv").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    for media_file_id in [
        ebook_file.to_string(),
        unmatched.to_string(),
        "01a1f51d-b4d0-7612-b428-7d695b6a08c4".to_owned(),
    ] {
        let response = support::play(&mut browser, support::PHONE, media_file_id).await;

        assert_eq!(response.status, StatusCode::NOT_FOUND, "{response:?}");
        assert_eq!(response.body["code"], "not_in_library");
    }
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = Client::new(&db).await;

    let media_file_id = "01a1f51d-b4d0-7612-b428-7d695b6a08c4";
    let response = support::play(&mut browser, support::PHONE, media_file_id).await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{response:?}");
}

/// Returns the names of the default Audio Track and Text Track of the master playlist that this
/// answer to a play streams from.
async fn default_tracks(
    browser: &mut Client,
    playback: &Value,
) -> (Option<String>, Option<String>) {
    let response = browser.get(playback["stream_url"].as_str().unwrap()).await;
    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    let master = response.body.as_str().unwrap();
    let default_of = |kind: &str| {
        let line = master.lines().find(|line| {
            line.starts_with(&format!("#EXT-X-MEDIA:TYPE={kind},")) && line.contains("DEFAULT=YES")
        })?;
        let (_, name) = line.split_once("NAME=\"")?;
        Some(name.split_once('"')?.0.to_owned())
    };
    (default_of("AUDIO"), default_of("SUBTITLES"))
}

/// Returns the ID of the track with this name, among those of a menu.
fn track_id(tracks: &Value, name: &str) -> Value {
    let tracks = tracks.as_array().unwrap();
    let track = tracks.iter().find(|track| track["name"] == name);
    track.unwrap_or_else(|| panic!("no {name} in {tracks:?}"))["id"].clone()
}

#[database_test]
async fn goes_on_in_the_languages_of_the_last_file_of_the_same_content(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let (first, second) = create_tv_show(&db).await;
    let movie =
        support::create_content(&db, ContentType::Movie, "9000005", "Example Movie", None).await;
    let movie_media = support::media_ids(&db, movie).await[0];
    let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
    let of_the_movie = support::create_media_file(&db, source_id, "Example Movie.mkv").await;
    support::hold_part(&db, of_the_movie, movie_media, 1).await;
    for media_file_id in [first, second, of_the_movie] {
        support::create_tracks(&db, media_file_id, 1080, &["en", "fr-CA"], &["en", "fr-CA"]).await;
    }
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let played = support::play(&mut browser, support::PHONE, first).await;
    let playback = &played.body["playback"];
    let preferred = default_tracks(&mut browser, playback).await;
    assert_eq!(preferred.0.as_deref(), Some("English"));

    let french_audio = track_id(&playback["audio_tracks"], "French (Canada)");
    let english_subtitles = track_id(&playback["text_tracks"], "English");
    let french = Some("French (Canada)".to_owned());
    for (media_file_id, text_track_id, expected) in [
        (
            second,
            english_subtitles.clone(),
            (french.clone(), Some("English".to_owned())),
        ),
        // Turned off
        (second, Value::Null, (french, None)),
        // Another Content
        (of_the_movie, english_subtitles, preferred),
    ] {
        let to_play = json!({
            "screen_id": support::PHONE,
            "media_file_id": media_file_id,
            "start_from": "beginning",
            "last_playing": {
                "media_file_id": first,
                "tracks": {"audio_track_id": french_audio, "text_track_id": text_track_id},
            },
        });
        let response = browser.put("/api/me/playback-session", to_play).await;
        assert_eq!(response.status, StatusCode::OK, "{response:?}");

        let tracks = default_tracks(&mut browser, &response.body["playback"]).await;
        assert_eq!(tracks, expected, "{media_file_id}");
    }
}
