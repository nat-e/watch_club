//! A Player in a browser that the Remote controls, on a real socket.

use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club::{
    db::Pool,
    domain::contents::{ContentType, MediaType},
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client, FakeScreen, LAPTOP, PHONE, ScreenServer};

const SESSION: &str = "/api/me/playback-session";
const COMMANDS: &str = "/api/me/playback-session/commands";

/// A User who plays the first of two Episodes on their laptop.
struct OnLaptop {
    server: ScreenServer,
    laptop: Client,
    phone: Client,
    media_file_ids: Vec<String>,
}

impl OnLaptop {
    async fn new(db: &Pool) -> Self {
        let context = support::app_context(db).await;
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

        let mut laptop = Client::with_context(context.clone());
        laptop.sign_in(&ada).await;
        let mut phone = Client::with_context(context.clone());
        phone.sign_in_app(&ada).await;
        support::play(&mut laptop, LAPTOP, &media_file_ids[0]).await;

        Self {
            server: ScreenServer::start(context).await,
            laptop,
            phone,
            media_file_ids,
        }
    }

    async fn connect_player(&self) -> FakeScreen {
        self.server
            .connect_player(LAPTOP, self.laptop.session_cookie())
            .await
    }

    /// Connects the Player, which shows the first Episode paused after a minute, and waits until the
    /// phone sees it.
    async fn connect_shown_player(&mut self) -> FakeScreen {
        let mut player = self.connect_player().await;
        let mut changes = self.phone.open_stream("/api/changes").await;
        changes.next_event().await.unwrap();
        player
            .report(shown(&self.media_file_ids[0], 60.0, true))
            .await;
        changes.next_event().await.unwrap();
        player
    }

    /// Returns what the phone's Remote controls, or null.
    async fn player_on_remote(&mut self) -> Value {
        let session = self.phone.get(SESSION).await.body;
        assert_eq!(session["tv"], Value::Null);
        session["player"].clone()
    }
}

/// Returns the report of a Player that shows this, on the tracks that it can't tell.
fn shown(media_file_id: &str, position_seconds: f64, is_paused: bool) -> Value {
    json!({
        "kind": "shown",
        "screen_name": "Chrome on Mac",
        "shown": {
            "media_file_id": media_file_id,
            "position_seconds": position_seconds,
            "is_paused": is_paused,
            "tracks": null,
            "quality": null,
        },
    })
}

/// Returns a command with no more than its kind.
fn command(kind: &str) -> Value {
    json!({ "kind": kind })
}

#[database_test]
async fn shows_what_it_reports_and_hears_the_remote(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut on_laptop = OnLaptop::new(&db).await;

    // Nothing to control until it reports
    let mut player = on_laptop.connect_player().await;
    assert_eq!(on_laptop.player_on_remote().await, Value::Null);
    drop(player);
    player = on_laptop.connect_shown_player().await;
    let on_remote = on_laptop.player_on_remote().await;
    assert_eq!(on_remote["screen_name"], "Chrome on Mac");
    assert_eq!(on_remote["media_file_id"], on_laptop.media_file_ids[0]);
    assert_eq!(on_remote["position_seconds"], 60.0);
    assert_eq!(on_remote["is_paused"], true);
    let up_next = on_laptop.phone.get(&format!("{SESSION}/up-next")).await;
    assert_eq!(
        up_next.body[0]["media_file_id"],
        on_laptop.media_file_ids[1]
    );

    let audio_track = &on_remote["audio_tracks"][1]["id"];
    let text_track = &on_remote["text_tracks"][0]["id"];
    for followed in [
        command("play"),
        command("pause"),
        json!({ "kind": "seek", "position_seconds": 90.5 }),
        json!({ "kind": "pick_audio", "track_id": audio_track }),
        json!({ "kind": "pick_subtitles", "track_id": text_track }),
        json!({ "kind": "pick_subtitles", "track_id": null }),
        json!({ "kind": "play_media_file", "media_file_id": on_laptop.media_file_ids[1] }),
    ] {
        let sent = on_laptop.phone.post(COMMANDS, followed.clone()).await;
        assert_eq!(sent.status, StatusCode::NO_CONTENT, "{sent:?}");
        assert_eq!(
            player.next_message().await.unwrap(),
            json!({ "kind": "command", "command": followed })
        );
    }

    for refused in [
        json!({ "kind": "pick_quality", "quality": "720p" }),
        command("stop_casting"),
        json!({ "kind": "pick_audio", "track_id": text_track }),
        json!({ "kind": "pick_subtitles", "track_id": audio_track }),
        json!({ "kind": "play_media_file", "media_file_id": LAPTOP }),
    ] {
        let answer = on_laptop.phone.post(COMMANDS, refused).await;
        assert_eq!(
            answer.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{answer:?}"
        );
        assert_eq!(answer.body["code"], "not_available");
    }
}

#[database_test]
async fn moves_on_by_itself_between_two_reports(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut on_laptop = OnLaptop::new(&db).await;
    let mut player = on_laptop.connect_shown_player().await;

    // Past the end of its 2 hours, where it stays
    let mut changes = on_laptop.phone.open_stream("/api/changes").await;
    changes.next_event().await.unwrap();
    let first_file = on_laptop.media_file_ids[0].clone();
    player.report(shown(&first_file, 7199.999, false)).await;
    changes.next_event().await.unwrap();

    let on_remote = on_laptop.player_on_remote().await;
    assert_eq!(on_remote["is_paused"], false);
    let position = on_remote["position_seconds"].as_f64().unwrap();
    assert!(position > 7199.999 && position <= 7200.0, "{position}");
}

#[database_test]
async fn is_out_of_reach_of_the_others(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut on_laptop = OnLaptop::new(&db).await;
    let grace = support::create_user(&db, "grace").await;
    let mut player = on_laptop.connect_shown_player().await;
    let mut graces_browser = on_laptop.laptop.clone();
    graces_browser.sign_in(&grace).await;

    let by_grace = graces_browser.post(COMMANDS, command("pause")).await;
    // Even with the ID of Ada's Player
    let mut graces_player = on_laptop
        .server
        .connect_player(LAPTOP, graces_browser.session_cookie())
        .await;
    let without_session = Client::new(&db)
        .await
        .get(&format!("/api/player?screen_id={LAPTOP}"))
        .await;

    assert_eq!(by_grace.status, StatusCode::CONFLICT, "{by_grace:?}");
    assert_eq!(by_grace.body["code"], "no_screen");
    assert_eq!(graces_player.next_message().await, Some(command("stop")));
    assert_eq!(without_session.status, StatusCode::UNAUTHORIZED);
    // Ada's is the first command it hears
    on_laptop.phone.post(COMMANDS, command("play")).await;
    assert_eq!(
        player.next_message().await.unwrap(),
        json!({ "kind": "command", "command": { "kind": "play" } })
    );
}

#[database_test]
async fn stops_once_another_screen_takes_over(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut on_laptop = OnLaptop::new(&db).await;
    let mut player = on_laptop.connect_shown_player().await;

    // On another computer
    support::play(&mut on_laptop.phone, PHONE, &on_laptop.media_file_ids[0]).await;
    assert_eq!(player.next_message().await, Some(command("stop")));
    assert_eq!(player.next_message().await, None);
    let mut new_player = on_laptop
        .server
        .connect_player(PHONE, on_laptop.laptop.session_cookie())
        .await;
    let mut changes = on_laptop.phone.open_stream("/api/changes").await;
    changes.next_event().await.unwrap();
    let mut report = shown(&on_laptop.media_file_ids[0], 60.0, true);
    report["screen_name"] = json!("Firefox on Linux");
    new_player.report(report).await;
    changes.next_event().await.unwrap();

    // The last one comes back, such as a laptop that wakes up
    let mut late_player = on_laptop.connect_player().await;
    assert_eq!(late_player.next_message().await, Some(command("stop")));
    assert_eq!(late_player.next_message().await, None);

    let on_remote = on_laptop.player_on_remote().await;
    assert_eq!(on_remote["screen_name"], "Firefox on Linux");
    let sent = on_laptop.phone.post(COMMANDS, command("pause")).await;
    assert_eq!(sent.status, StatusCode::NO_CONTENT, "{sent:?}");
    assert_eq!(new_player.next_message().await.unwrap()["kind"], "command");
}

#[database_test]
async fn leaves_the_remote_as_soon_as_its_socket_closes_and_can_come_back(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut on_laptop = OnLaptop::new(&db).await;
    let player = on_laptop.connect_shown_player().await;

    let mut changes = on_laptop.phone.open_stream("/api/changes").await;
    changes.next_event().await.unwrap();
    drop(player);

    let event = changes.next_event().await.unwrap();
    assert_eq!(event, r#"data: {"kind":"playback_session"}"#);
    assert_eq!(on_laptop.player_on_remote().await, Value::Null);
    let refused = on_laptop.phone.post(COMMANDS, command("pause")).await;
    assert_eq!(refused.body["code"], "no_screen");

    let _player = on_laptop.connect_shown_player().await;
    assert_ne!(on_laptop.player_on_remote().await, Value::Null);
}

#[database_test]
async fn stops_at_the_next_report_once_its_browser_signs_out(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut on_laptop = OnLaptop::new(&db).await;
    let mut player = on_laptop.connect_shown_player().await;

    on_laptop.laptop.post_without_body("/api/auth/logout").await;
    player.report(command("pong")).await;

    assert_eq!(player.next_message().await, Some(command("stop")));
    assert_eq!(player.next_message().await, None);
    assert_eq!(on_laptop.player_on_remote().await, Value::Null);
}

#[database_test]
async fn refuses_the_pages_of_other_origins(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let on_laptop = OnLaptop::new(&db).await;

    // The browser sends its cookie from a sibling subdomain too
    for site in ["same-site", "cross-site", "none"] {
        let refused = on_laptop
            .server
            .connect_player_from(site, LAPTOP, on_laptop.laptop.session_cookie())
            .await;

        assert_eq!(refused.err(), Some(StatusCode::FORBIDDEN), "{site}");
    }
}
