use axum::http::{
    Method, StatusCode,
    header::{
        ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN,
        ORIGIN,
    },
};
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club::{
    db::Pool,
    domain::{
        contents::{ContentType, MediaType},
        library::media_files::MediaFileId,
    },
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client, LAPTOP, PHONE, Response};

const PATH: &str = "/api/screen/media-file";

/// Saves a TV Show with two Episodes in the Library, in English and in French, and returns their videos.
async fn create_episodes(db: &Pool) -> Vec<MediaFileId> {
    let tv_show =
        support::create_content(db, ContentType::TvShow, "9000004", "Example Show", None).await;
    let source_id = support::create_filesystem_source(db, MediaType::TvShowEpisode).await;
    let mut media_files = Vec::new();
    for episode in support::add_released_season(db, tv_show, 2).await {
        let path = format!("Example Show/{}.mkv", media_files.len());
        let media_file_id = support::create_media_file(db, source_id, &path).await;
        support::hold_part(db, media_file_id, episode, 1).await;
        support::create_tracks(db, media_file_id, 1080, &["en", "fr"], &["en", "fr"]).await;
        media_files.push(media_file_id);
    }
    media_files
}

/// Returns the names of the Qualities in the master playlist of this Playback.
async fn listed_qualities(client: &mut Client, playback: &Value) -> Vec<String> {
    let master = client.get(playback["stream_url"].as_str().unwrap()).await;
    assert_eq!(master.status, StatusCode::OK, "{master:?}");
    let master = master.body.as_str().unwrap();
    master
        .lines()
        .filter(|line| line.starts_with("video/"))
        .filter_map(|line| line.split(".m3u8").next()?.rsplit('/').next())
        .map(str::to_owned)
        .collect()
}

async fn open(client: &mut Client, screen_token: &str, body: Value) -> Response {
    client.put_as_screen(PATH, screen_token, body).await
}

#[database_test]
async fn answers_with_what_the_screen_plays(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let episodes = create_episodes(&db).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;
    let played = support::play(&mut browser, PHONE, episodes[0]).await;
    let first = &played.body["playback"];

    let moved = open(
        &mut browser,
        support::screen_token(&played),
        json!({
            "media_file_id": episodes[1],
            "start_from": "beginning",
            "last_playing": {
                "media_file_id": episodes[0],
                "tracks": {
                    "audio_track_id": first["audio_tracks"][1]["id"],
                    "text_track_id": first["text_tracks"][0]["id"],
                },
            },
            "quality": "720p",
        }),
    )
    .await;

    assert_eq!(moved.status, StatusCode::OK, "{moved:?}");
    let second = moved.body;
    assert_eq!(second["media_file_id"], episodes[1].to_string());
    assert_eq!(second["start_seconds"], 0.0);
    assert_eq!(second["locale"], "en-US");
    assert_eq!(second["next"], Value::Null);
    assert_eq!(second["previous"]["media_file_id"], episodes[0].to_string());
    assert_eq!(
        second["starting_tracks"],
        json!({
            "audio_track_id": second["audio_tracks"][1]["id"],
            "text_track_id": second["text_tracks"][0]["id"],
        })
    );
    // It lists them all, and streams the one it asked for
    let names: Vec<_> = second["qualities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|quality| quality["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["original", "720p", "480p"]);
    assert_eq!(listed_qualities(&mut browser, &second).await, ["720p"]);
    let without_quality = json!({ "media_file_id": episodes[1], "start_from": "beginning" });
    let token = support::screen_token(&played);
    let in_auto = open(&mut browser, token, without_quality).await.body;
    assert_eq!(listed_qualities(&mut browser, &in_auto).await, names);
}

#[database_test]
async fn refuses_a_file_that_cant_play_and_a_screen_that_lost_the_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let episodes = create_episodes(&db).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;
    let played = support::play(&mut browser, PHONE, episodes[0]).await;
    let token = support::screen_token(&played);
    let to_open = |media_file_id: String| json!({ "media_file_id": media_file_id, "start_from": "last_position" });

    let unknown = "01a1f51d-b4d0-7612-b428-7d695b6a08c4".to_owned();
    let not_found = open(&mut browser, token, to_open(unknown)).await;
    support::play(&mut browser, LAPTOP, episodes[0]).await;
    let elsewhere = open(&mut browser, token, to_open(episodes[1].to_string())).await;

    assert_eq!(not_found.status, StatusCode::NOT_FOUND, "{not_found:?}");
    assert_eq!(not_found.body["code"], "not_found");
    assert_eq!(elsewhere.status, StatusCode::CONFLICT, "{elsewhere:?}");
    assert_eq!(elsewhere.body["code"], "playing_elsewhere");
}

#[database_test]
async fn takes_nothing_but_a_screen_token(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let episodes = create_episodes(&db).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&ada).await;
    let mut app = Client::new(&db).await;
    app.sign_in_app(&ada).await;
    let played = support::play(&mut browser, PHONE, episodes[0]).await;
    let token = support::screen_token(&played);
    let to_open = json!({ "media_file_id": episodes[1], "start_from": "beginning" });
    let position = json!({ "media_file_id": episodes[0], "position_seconds": 60.0 });

    // The session cookie, and a session token
    for client in [&mut browser, &mut app] {
        let opened = client.put(PATH, to_open.clone()).await;
        let saved = client.put("/api/screen/position", position.clone()).await;
        assert_eq!(opened.status, StatusCode::UNAUTHORIZED, "{opened:?}");
        assert_eq!(saved.status, StatusCode::UNAUTHORIZED, "{saved:?}");
    }

    browser.post_without_body("/api/auth/logout").await;
    let signed_out = open(&mut browser, token, to_open).await;
    assert_eq!(signed_out.status, StatusCode::UNAUTHORIZED);
    assert_eq!(signed_out.body["code"], "unauthorized");
}

#[database_test]
async fn answers_the_page_of_another_origin(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut tv = Client::new(&db).await;
    let from_the_receiver_page = [
        (ORIGIN, "https://cast.example.com"),
        (axum::http::header::ACCESS_CONTROL_REQUEST_METHOD, "PUT"),
        (
            axum::http::header::ACCESS_CONTROL_REQUEST_HEADERS,
            "authorization,content-type",
        ),
    ];

    for uri in [PATH, "/api/screen/position"] {
        // What a browser asks before it sends the request
        let preflight = tv
            .send_with_headers(Method::OPTIONS, uri, &from_the_receiver_page)
            .await;
        assert_eq!(preflight.status, StatusCode::OK, "{preflight:?}");
        let header = |name| preflight.headers[name].to_str().unwrap().to_owned();
        assert_eq!(header(ACCESS_CONTROL_ALLOW_ORIGIN), "*");
        assert_eq!(header(ACCESS_CONTROL_ALLOW_METHODS), "PUT");
        // By its name, which `*` leaves out
        assert_eq!(
            header(ACCESS_CONTROL_ALLOW_HEADERS),
            "authorization,content-type"
        );
        let refused = tv.put_as_screen(uri, "wrong", json!({})).await;
        assert_eq!(refused.status, StatusCode::UNAUTHORIZED);
        assert_eq!(refused.headers[ACCESS_CONTROL_ALLOW_ORIGIN], "*");
    }

    let elsewhere = tv
        .send_with_headers(
            Method::OPTIONS,
            "/api/me/playback-session",
            &from_the_receiver_page,
        )
        .await;
    assert!(!elsewhere.headers.contains_key(ACCESS_CONTROL_ALLOW_ORIGIN));
}
