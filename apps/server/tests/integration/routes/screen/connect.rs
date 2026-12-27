//! The socket of a Screen, and what its token opens.

use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club::{
    AppContext,
    db::Pool,
    domain::contents::{ContentType, MediaType},
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client, FakeScreen, LAPTOP, PHONE, ScreenServer};

const SESSION: &str = "/api/me/playback-session";
const COMMANDS: &str = "/api/me/playback-session/commands";
const CAST: &str = "/api/me/playback-session/cast";

/// A User who plays a Movie on their laptop, and controls it from their phone.
struct OnLaptop {
    server: ScreenServer,
    laptop: Client,
    phone: Client,
    media_file_id: String,
    stream_url: String,
    screen_token: String,
}

impl OnLaptop {
    async fn new(db: &Pool, context: AppContext) -> Self {
        let ada = support::create_user(db, "ada").await;
        let movie =
            support::create_content(db, ContentType::Movie, "9000001", "Example Movie", None).await;
        let media_id = support::media_ids(db, movie).await[0];
        let source_id = support::create_filesystem_source(db, MediaType::Movie).await;
        let media_file_id = support::create_media_file(db, source_id, "Example Movie.mkv").await;
        support::hold_part(db, media_file_id, media_id, 1).await;
        support::create_tracks(db, media_file_id, 1080, &["en"], &["en"]).await;

        let mut laptop = Client::with_context(context.clone());
        laptop.sign_in(&ada).await;
        let mut phone = Client::with_context(context.clone());
        phone.sign_in_app(&ada).await;
        let played = support::play(&mut laptop, LAPTOP, media_file_id).await;
        assert_eq!(played.status, StatusCode::OK, "{played:?}");

        Self {
            server: ScreenServer::start(context).await,
            laptop,
            phone,
            media_file_id: media_file_id.to_string(),
            stream_url: played.body["playback"]["stream_url"]
                .as_str()
                .unwrap()
                .to_owned(),
            screen_token: support::screen_token(&played).to_owned(),
        }
    }

    /// Connects the Screen with this token, which shows the Movie, and waits until the phone sees it.
    async fn connect_shown(&self, screen_token: &str) -> FakeScreen {
        let mut screen = self.server.connect(screen_token).await;
        let mut changes = self.phone.open_stream("/api/changes").await;
        changes.next_event().await.unwrap();
        screen.show(&self.media_file_id, true).await;
        changes.next_event().await.unwrap();
        screen
    }

    /// Returns the answer to a cast from the laptop, a minute in.
    async fn cast(&mut self) -> support::Response {
        let shown = json!({
            "screen_id": LAPTOP,
            "tv_name": "Living Room",
            "media_file_id": self.media_file_id,
            "position_seconds": 60.0,
            "is_paused": false,
            "tracks": { "audio_track_id": null, "text_track_id": null },
            "quality": null,
        });
        self.laptop.post(CAST, shown).await
    }
}

fn released() -> Value {
    json!({ "kind": "released" })
}

#[database_test]
async fn reports_and_follows_the_remote_until_it_is_stopped(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let mut on_laptop = OnLaptop::new(&db, context).await;
    let mut screen = on_laptop.connect_shown(&on_laptop.screen_token).await;

    let session = on_laptop.phone.get(SESSION).await.body;
    assert_eq!(session["screen"]["id"], LAPTOP);
    assert_eq!(session["screen"]["kind"], "phone");
    assert_eq!(session["playing"]["position_seconds"], 60.0);

    // Something it can't read doesn't end the connection
    screen.report(json!({ "kind": "dance" })).await;
    screen.report(json!({ "kind": "pong" })).await;
    for command in [
        json!({ "kind": "seek", "position_seconds": 90.5 }),
        json!({ "kind": "pick_subtitles", "track_id": null }),
        json!({
            "kind": "open",
            "media_file_id": on_laptop.media_file_id,
            "position_seconds": 0.0,
            "tracks": null,
            "quality": null,
            "is_paused": false,
        }),
        json!({ "kind": "stop" }),
    ] {
        let sent = on_laptop.phone.post(COMMANDS, command.clone()).await;
        assert_eq!(sent.status, StatusCode::NO_CONTENT, "{sent:?}");
        assert_eq!(
            screen.next_message().await.unwrap(),
            json!({ "kind": "command", "command": command })
        );
    }
    assert_eq!(screen.next_message().await, None);

    let mut late = on_laptop.server.connect(&on_laptop.screen_token).await;
    assert_eq!(late.next_message().await, Some(released()));
    assert_eq!(late.next_message().await, None);
}

#[database_test]
async fn hears_that_it_lost_the_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let mut on_laptop = OnLaptop::new(&db, context).await;
    let mut screen = on_laptop.connect_shown(&on_laptop.screen_token).await;

    let on_the_laptop = support::play(&mut on_laptop.phone, PHONE, &on_laptop.media_file_id).await;
    assert_eq!(
        on_the_laptop.body,
        json!({ "kind": "on_active_screen" }),
        "{on_the_laptop:?}"
    );
    let take_over = json!({
        "screen": { "id": PHONE, "kind": "phone", "name": "iPhone" },
        "media_file_id": on_laptop.media_file_id,
        "take_over": true,
    });
    let here = on_laptop.phone.put(SESSION, take_over).await;

    assert_eq!(here.body["kind"], "here", "{here:?}");
    assert_eq!(here.body["playback"]["start_seconds"], 60.0);
    assert_eq!(screen.next_message().await, Some(released()));
    assert_eq!(screen.next_message().await, None);
}

#[database_test]
async fn hears_that_its_device_signed_out(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let mut on_laptop = OnLaptop::new(&db, context).await;
    let mut screen = on_laptop.connect_shown(&on_laptop.screen_token).await;

    on_laptop.laptop.post_without_body("/api/auth/logout").await;
    screen.report(json!({ "kind": "pong" })).await;

    assert_eq!(screen.next_message().await, Some(released()));
    assert_eq!(screen.next_message().await, None);
    // Rather than a refusal, which it can't tell from a server that restarts
    let mut late = on_laptop.server.connect(&on_laptop.screen_token).await;
    assert_eq!(late.next_message().await, Some(released()));
}

#[database_test]
async fn takes_over_from_the_player_that_cast(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let mut on_laptop = OnLaptop::new(&db, context).await;
    let mut player = on_laptop.connect_shown(&on_laptop.screen_token).await;
    let cast = on_laptop.cast().await;
    assert_eq!(cast.status, StatusCode::OK, "{cast:?}");

    let mut tv = on_laptop
        .server
        .connect(cast.body["token"].as_str().unwrap())
        .await;

    assert_eq!(player.next_message().await, Some(released()));
    let told = tv.next_message().await.unwrap();
    assert_eq!(told["command"]["kind"], "open");
    assert_eq!(told["command"]["media_file_id"], on_laptop.media_file_id);
    assert_eq!(told["command"]["position_seconds"], 60.0);
    let session = on_laptop.phone.get(SESSION).await.body;
    assert_eq!(session["screen"]["kind"], "tv");
    assert_eq!(session["screen"]["name"], "Living Room");
}

#[database_test]
async fn takes_no_other_token(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let on_laptop = OnLaptop::new(&db, context).await;
    let (_, query) = on_laptop.stream_url.split_once("?token=").unwrap();
    let stream_token = query.split('&').next().unwrap();

    for token in [stream_token, "nothing", ""] {
        let refused = on_laptop.server.try_connect(token).await;
        assert_eq!(refused.err(), Some(StatusCode::UNAUTHORIZED), "{token}");
    }
}

#[database_test]
async fn its_token_opens_nothing_else(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let mut on_laptop = OnLaptop::new(&db, context.clone()).await;
    let (stream, _) = on_laptop.stream_url.split_once("?token=").unwrap();
    let with_token = format!("{stream}?token={}", on_laptop.screen_token);

    let mut thief = Client::with_context(context);
    let streamed = thief.get(&with_token).await;
    thief.set_bearer_token(&on_laptop.screen_token);
    for uri in ["/api/me", SESSION, "/api/watching-now", "/api/changes"] {
        let refused = thief.get(uri).await;
        assert_eq!(refused.status, StatusCode::UNAUTHORIZED, "{uri}");
    }
    let refused = support::play(&mut thief, PHONE, &on_laptop.media_file_id).await;

    assert_eq!(refused.status, StatusCode::UNAUTHORIZED, "{refused:?}");
    assert_eq!(streamed.status, StatusCode::UNAUTHORIZED, "{streamed:?}");
    // Even beside the cookie
    on_laptop.laptop.set_bearer_token(&on_laptop.screen_token);
    let beside_cookie = on_laptop.laptop.get("/api/me").await;
    assert_eq!(beside_cookie.status, StatusCode::UNAUTHORIZED);
}
