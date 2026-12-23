use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club::{
    db::Pool,
    domain::contents::{ContentType, MediaId, MediaType},
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn returns_the_media_file_of_a_movie_with_its_stream_url(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
    let movie_id = support::create_content(
        &db,
        ContentType::Movie,
        "9000001",
        "Adélie",
        Some("2003-10-08"),
    )
    .await;
    let media_id = support::media_ids(&db, movie_id).await[0];
    let media_file_id =
        support::create_media_file(&db, source_id, "Adélie (2003)/Adélie (2003).mkv").await;
    support::hold_part(&db, media_file_id, media_id, 1).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = support::play(&mut browser, support::PHONE, media_id).await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(response.body["screen"], "player");
    assert_eq!(response.body["playback"]["content"]["title"], "Adélie");
    assert_eq!(
        response.body["playback"]["content"]["content_type"],
        "movie"
    );
    assert_eq!(
        response.body["playback"]["media"]["id"],
        media_id.to_string()
    );
    assert_eq!(response.body["playback"]["previous_episode"], Value::Null);
    assert_eq!(response.body["playback"]["next_episode"], Value::Null);
    assert_eq!(response.body["playback"]["start"], Value::Null);
    let media_files = response.body["playback"]["media_files"].as_array().unwrap();
    assert_eq!(media_files.len(), 1);
    assert_eq!(media_files[0]["media_file_id"], media_file_id.to_string());
    assert_eq!(media_files[0]["parts"][0]["number"], 1);
    let stream_url = media_files[0]["stream_url"].as_str().unwrap();
    assert!(
        stream_url.starts_with(&format!(
            "/api/media-files/{media_file_id}/stream/main.m3u8?token="
        )),
        "{stream_url}",
    );
}

#[database_test]
async fn plays_the_copy_that_holds_the_most_parts(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let source_id = support::create_filesystem_source(&db, MediaType::SportsEvent).await;
    let event_id = support::create_content(
        &db,
        ContentType::SportsEvent,
        "ev-9000002",
        "ICF 112",
        Some("2024-05-11"),
    )
    .await;
    let media_id = support::media_ids(&db, event_id).await[0];
    let whole_event = support::create_media_file(&db, source_id, "ICF 112/ICF 112.mkv").await;
    support::hold_part(&db, whole_event, media_id, 1).await;
    support::hold_part(&db, whole_event, media_id, 2).await;
    let prelims = support::create_media_file(&db, source_id, "ICF 112/ICF 112 - Prelims.mkv").await;
    support::hold_part(&db, prelims, media_id, 1).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = support::play(&mut browser, support::PHONE, media_id).await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    let media_files = response.body["playback"]["media_files"].as_array().unwrap();
    assert_eq!(media_files.len(), 1, "{media_files:?}");
    assert_eq!(media_files[0]["media_file_id"], whole_event.to_string());
    assert_eq!(media_files[0]["parts"].as_array().unwrap().len(), 2);
}

#[database_test]
async fn plays_the_tv_show_episodes_in_the_library_around_the_one_playing(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let source_id = support::create_filesystem_source(&db, MediaType::TvShowEpisode).await;
    let tv_show_id = support::create_content(
        &db,
        ContentType::TvShow,
        "9000004",
        "Corner Booth",
        Some("1996-10-03"),
    )
    .await;
    let episodes = support::add_episodes(
        &db,
        tv_show_id,
        &[
            (1, 1, "The Pilot"),
            (1, 2, "The Kettle at the End"),
            (1, 3, "The Umbrella"),
            (1, 4, "The Upstairs Neighbour's Piano"),
        ],
    )
    .await;
    // The third Episode isn't in the Library, and isn't released either, so the Player leaves it
    // out
    for (number, episode) in [(1, episodes[0]), (2, episodes[1]), (4, episodes[3])] {
        let media_file_id =
            support::create_media_file(&db, source_id, &format!("Corner Booth/S01E0{number}.mkv"))
                .await;
        support::hold_part(&db, media_file_id, episode, 1).await;
    }
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = support::play(&mut browser, support::PHONE, episodes[1]).await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(
        response.body["playback"]["previous_episode"],
        json!({"id": episodes[0], "group_number": 1, "number_in_group": 1, "is_in_library": true}),
    );
    assert_eq!(
        response.body["playback"]["next_episode"],
        json!({"id": episodes[3], "group_number": 1, "number_in_group": 4, "is_in_library": true}),
    );
}

#[database_test]
async fn plays_the_next_tv_show_episode_that_the_media_files_playing_dont_hold(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let episodes = add_corner_booth_with_a_file_of_two_episodes(&db).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    // Episode 2 plays from the file of Episodes 2 and 3
    let response = support::play(&mut browser, support::PHONE, episodes[1]).await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(
        response.body["playback"]["previous_episode"],
        json!({"id": episodes[0], "group_number": 1, "number_in_group": 1, "is_in_library": true}),
    );
    assert_eq!(
        response.body["playback"]["next_episode"],
        json!({"id": episodes[3], "group_number": 1, "number_in_group": 4, "is_in_library": true}),
    );
}

#[database_test]
async fn plays_back_the_tv_show_episode_before_it_even_when_the_file_playing_holds_it(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let episodes = add_corner_booth_with_a_file_of_two_episodes(&db).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    // Episode 3 plays from the file of Episodes 2 and 3, which Previous goes back into
    let response = support::play(&mut browser, support::PHONE, episodes[2]).await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(
        response.body["playback"]["previous_episode"],
        json!({"id": episodes[1], "group_number": 1, "number_in_group": 2, "is_in_library": true}),
    );
    assert_eq!(
        response.body["playback"]["next_episode"],
        json!({"id": episodes[3], "group_number": 1, "number_in_group": 4, "is_in_library": true}),
    );
}

/// Saves Corner Booth with its first four Episodes in the Library, one file holding Episodes 2 and
/// 3, and returns the Episodes' IDs in order.
async fn add_corner_booth_with_a_file_of_two_episodes(db: &Pool) -> Vec<MediaId> {
    let source_id = support::create_filesystem_source(db, MediaType::TvShowEpisode).await;
    let tv_show_id = support::create_content(
        db,
        ContentType::TvShow,
        "9000004",
        "Corner Booth",
        Some("1996-10-03"),
    )
    .await;
    let episodes = support::add_episodes(
        db,
        tv_show_id,
        &[
            (1, 1, "The Pilot"),
            (1, 2, "The Kettle"),
            (1, 3, "The Umbrella"),
            (1, 4, "The Upstairs Neighbour's Piano"),
        ],
    )
    .await;

    let second_and_third =
        support::create_media_file(db, source_id, "Corner Booth/S01E02-E03.mkv").await;
    support::hold_part(db, second_and_third, episodes[1], 1).await;
    support::hold_part(db, second_and_third, episodes[2], 1).await;
    for (path, episode) in [
        ("Corner Booth/S01E01.mkv", episodes[0]),
        ("Corner Booth/S01E04.mkv", episodes[3]),
    ] {
        let media_file_id = support::create_media_file(db, source_id, path).await;
        support::hold_part(db, media_file_id, episode, 1).await;
    }

    episodes
}

#[database_test]
async fn plays_the_specials_after_the_seasons(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let source_id = support::create_filesystem_source(&db, MediaType::TvShowEpisode).await;
    let tv_show_id = support::create_content(
        &db,
        ContentType::TvShow,
        "9000004",
        "Corner Booth",
        Some("1996-10-03"),
    )
    .await;
    let episodes = support::add_episodes(
        &db,
        tv_show_id,
        &[(0, 1, "The Making Of"), (1, 1, "The Pilot")],
    )
    .await;
    for (path, episode) in [
        ("Corner Booth/S00E01.mkv", episodes[0]),
        ("Corner Booth/S01E01.mkv", episodes[1]),
    ] {
        let media_file_id = support::create_media_file(&db, source_id, path).await;
        support::hold_part(&db, media_file_id, episode, 1).await;
    }
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = support::play(&mut browser, support::PHONE, episodes[1]).await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(response.body["playback"]["previous_episode"], Value::Null);
    assert_eq!(
        response.body["playback"]["next_episode"],
        json!({"id": episodes[0], "group_number": 0, "number_in_group": 1, "is_in_library": true}),
    );
}

#[database_test]
async fn answers_not_found_for_a_media_without_a_media_file(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let movie_id = support::create_content(
        &db,
        ContentType::Movie,
        "9000001",
        "Adélie",
        Some("2003-10-08"),
    )
    .await;
    let media_id = support::media_ids(&db, movie_id).await[0];
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = support::play(&mut browser, support::PHONE, media_id).await;

    assert_eq!(response.status, StatusCode::NOT_FOUND, "{response:?}");
    assert_eq!(response.body["code"], "not_in_library");
}

#[database_test]
async fn answers_not_found_for_a_book_which_the_player_cant_play(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let source_id = support::create_filesystem_source(&db, MediaType::Ebook).await;
    let book =
        support::create_content(&db, ContentType::Book, "9000102", "Example Book", None).await;
    let media_id = support::media_ids(&db, book).await[0];
    let ebook_file = support::create_ebook_file(&db, source_id, "Example Book.epub").await;
    support::hold_part(&db, ebook_file, media_id, 1).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = support::play(&mut browser, support::PHONE, media_id).await;

    assert_eq!(response.status, StatusCode::NOT_FOUND, "{response:?}");
    assert_eq!(response.body["code"], "not_in_library");
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut browser = Client::new(&db).await;

    let response = browser
        .put(
            "/api/me/playback-session",
            json!({
                "screen_id": support::PHONE,
                "media_id": "01a1f51d-b4d0-7612-b428-7d695b6a08c4",
            }),
        )
        .await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{response:?}");
}
