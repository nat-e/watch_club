//! A cast from end to end, with a TV on a real socket.

use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club::{
    AppContext,
    db::Pool,
    domain::contents::{ContentType, MediaType},
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client, FakeScreen, ScreenServer};

/// A User who plays two Episodes, the first of which they cast.
struct Casting {
    server: ScreenServer,
    browser: Client,
    /// The first Episode's
    stream_url: String,
    media_file_ids: Vec<String>,
    token: String,
}

impl Casting {
    async fn new(db: &Pool, context: AppContext) -> Self {
        let ada = support::create_user(db, "ada").await;
        let tv_show =
            support::create_content(db, ContentType::TvShow, "9000002", "Example Show", None).await;
        let episodes = support::add_released_season(db, tv_show, 2).await;
        let source_id = support::create_filesystem_source(db, MediaType::TvShowEpisode).await;
        let mut media_file_ids = Vec::new();
        for (index, &episode) in episodes.iter().enumerate() {
            let path = format!("Example Show S01E0{}.mkv", index + 1);
            let media_file_id = support::create_media_file(db, source_id, &path).await;
            support::hold_part(db, media_file_id, episode, 1).await;
            support::create_tracks(db, media_file_id, 1080, &["en", "fr"], &["en"]).await;
            media_file_ids.push(media_file_id.to_string());
        }

        let mut browser = Client::with_context(context.clone());
        browser.sign_in(&ada).await;
        let played = support::play(&mut browser, support::PHONE, &media_file_ids[0]).await;
        let stream_url = played.body["playback"]["stream_url"]
            .as_str()
            .unwrap()
            .to_owned();
        let shown = json!({
            "screen_id": support::PHONE,
            "tv_name": "Living Room",
            "media_file_id": media_file_ids[0],
            "position_seconds": 60.0,
            "is_paused": true,
            "tracks": null,
            "quality": "720p",
        });
        let cast = browser.post("/api/me/playback-session/cast", shown).await;
        assert_eq!(cast.status, StatusCode::OK, "{cast:?}");

        Self {
            server: ScreenServer::start(context).await,
            browser,
            stream_url,
            media_file_ids,
            token: cast.body["token"].as_str().unwrap().to_owned(),
        }
    }

    async fn connect_tv(&self) -> FakeScreen {
        self.server.connect_tv(&self.token).await
    }

    async fn command(&mut self, command: Value) {
        let response = self
            .browser
            .post("/api/me/playback-session/commands", command)
            .await;
        assert_eq!(response.status, StatusCode::NO_CONTENT, "{response:?}");
    }

    async fn session(&mut self) -> Value {
        self.browser.get("/api/me/playback-session").await.body
    }
}

#[database_test]
async fn plays_what_it_is_told_and_reports_it(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let mut casting = Casting::new(&db, context).await;

    // It takes over where the Player was, and streams it in the Quality picked
    let mut tv = casting.connect_tv().await;
    let state = tv.next_message().await.unwrap();
    assert_eq!(state["kind"], "state");
    assert_eq!(state["locale"], "en-US");
    assert_eq!(
        state["playback"]["media_file_id"],
        casting.media_file_ids[0]
    );
    assert_eq!(state["playback"]["position_seconds"], 60.0);
    assert_eq!(state["playback"]["is_paused"], true);
    let stream = casting
        .browser
        .get(state["stream_url"].as_str().unwrap())
        .await;
    assert_eq!(stream.status, StatusCode::OK, "{stream:?}");
    let playlist = stream.body.as_str().unwrap();
    assert_eq!(playlist.matches("#EXT-X-STREAM-INF").count(), 1);
    assert!(playlist.contains("/720p.m3u8"), "{playlist}");
    let session = casting.session().await;
    assert_eq!(session["tv"], state["playback"]);

    // Pause and seek go to the TV, which reports what it did
    casting
        .command(json!({ "kind": "seek", "position_seconds": 90.0 }))
        .await;
    assert_eq!(
        tv.next_message().await.unwrap(),
        json!({ "kind": "seek", "position_seconds": 90.0 })
    );
    // Nor does something it can't read end the connection
    tv.report(json!({ "kind": "dance" })).await;
    tv.report(json!({
        "kind": "error", "code": 905, "reason": "LOAD_FAILED", "shaka_code": null,
        "is_fatal": false,
    }))
    .await;
    tv.report(json!({ "kind": "pong" })).await;

    // Its end plays the next Episode
    tv.report(json!({ "kind": "ended", "media_file_id": casting.media_file_ids[0] }))
        .await;
    let next = tv.next_message().await.unwrap();
    assert_eq!(next["playback"]["media_file_id"], casting.media_file_ids[1]);

    casting.command(json!({ "kind": "stop_casting" })).await;
    assert_eq!(tv.next_message().await.unwrap(), json!({ "kind": "stop" }));
    assert_eq!(tv.next_message().await, None);
    assert_eq!(casting.session().await, Value::Null);

    // It can't come back
    let mut tv = casting.connect_tv().await;
    assert_eq!(tv.next_message().await.unwrap(), json!({ "kind": "stop" }));
    assert_eq!(tv.next_message().await, None);
}

#[database_test]
async fn disconnects_the_tv_as_soon_as_its_socket_closes(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let mut casting = Casting::new(&db, context).await;
    let mut tv = casting.connect_tv().await;
    tv.next_message().await.unwrap();

    let mut changes = casting.browser.open_stream("/api/changes").await;
    let ping = changes.next_event().await.unwrap();
    drop(tv);

    assert_eq!(ping, "event: ping\ndata: alive");
    let event = changes.next_event().await.unwrap();
    assert_eq!(event, r#"data: {"kind":"playback_session"}"#);
    let session = casting.session().await;
    assert_eq!(session["tv"], Value::Null);
}

#[database_test]
async fn keeps_tv_tokens_and_stream_tokens_apart(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let mut casting = Casting::new(&db, context).await;
    let (stream, query) = casting.stream_url.split_once("?token=").unwrap();
    let stream_token = query.split('&').next().unwrap();

    let mut tv = casting.server.connect_tv(stream_token).await;
    let streamed = casting
        .browser
        .get(&format!("{stream}?token={}", casting.token))
        .await;

    assert_eq!(tv.next_message().await.unwrap(), json!({ "kind": "stop" }));
    assert_eq!(tv.next_message().await, None);
    assert_eq!(streamed.status, StatusCode::UNAUTHORIZED, "{streamed:?}");
    assert_eq!(casting.session().await["screen_id"], support::PHONE);
}
