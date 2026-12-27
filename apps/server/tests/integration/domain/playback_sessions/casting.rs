//! Casting: which TV gets a User's Playback Session from their Player, when, and what it has to play.

use std::time::Duration;

use futures_util::{FutureExt as _, StreamExt as _};
use sqlx::PgPool;
use tokio::time;
use watch_club::{
    changes::Change,
    db::Pool,
    domain::{
        contents::MediaType,
        playback::PlayingTracks,
        playback_sessions::{
            self, PlayerSnapshot, ScreenCommand, ScreenConnection, ScreenError, ScreenKind,
            ScreenMessage, ScreenReport, ScreenTicket, Screens,
        },
    },
};
use watch_club_test_macros::database_test;

use super::{Viewer, assert_playing_elsewhere, laptop, open_message, phone, show};
use crate::support;

/// A User who watches the first Episode on their connected phone, 60 seconds in, and casts it.
struct Cast {
    viewer: Viewer,
    on_phone: ScreenConnection,
}

impl Cast {
    async fn new(db: &Pool) -> Self {
        let viewer = Viewer::new(db).await;
        let on_phone = viewer.watch_on(phone()).await;
        Self { viewer, on_phone }
    }

    /// Returns what the phone shows: the second Audio Track without subtitles, in 720p.
    async fn snapshot(&self) -> PlayerSnapshot {
        let first = self.viewer.media_files[0];
        let offered = self.viewer.play(phone(), first).await.unwrap();
        PlayerSnapshot {
            tracks: PlayingTracks {
                audio_track_id: Some(offered.audio_tracks[1].id),
                text_track_id: None,
            },
            quality: Some("720p".to_owned()),
            ..support::shown(first, 60).snapshot
        }
    }

    async fn prepare(&self, shown: PlayerSnapshot) -> Result<ScreenTicket, ScreenError> {
        playback_sessions::prepare_cast(
            &self.viewer.context,
            &self.viewer.user,
            self.viewer.session.id(),
            phone().id,
            "Living Room".to_owned(),
            shown,
        )
        .await
    }
}

/// Returns the message that has a TV go on with what the Player showed.
fn go_on_with(shown: &PlayerSnapshot) -> ScreenMessage {
    ScreenMessage::Command {
        command: ScreenCommand::Open {
            media_file_id: shown.media_file_id,
            position: Some(shown.position),
            tracks: Some(shown.tracks),
            quality: shown.quality.clone(),
            is_paused: shown.is_paused,
        },
    }
}

#[database_test]
async fn hands_what_the_player_showed_to_the_tv(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut cast = Cast::new(&db).await;
    let shown = cast.snapshot().await;
    let viewer = &cast.viewer;
    let mut changes = Box::pin(viewer.context.changes.subscribe(&viewer.user));

    let ticket = cast.prepare(shown.clone()).await.unwrap();

    // Nothing changes until the TV is there
    assert_eq!(ticket.screen.kind, ScreenKind::Tv);
    assert!(ticket.is_chromecast);
    assert_eq!(changes.next().now_or_never(), None);
    assert_eq!(viewer.screen_on_remote().await.as_deref(), Some("iPhone"));
    let phone_ticket = viewer.ticket(phone());
    viewer.save_position(&phone_ticket, 60).await.unwrap();

    let mut tv = viewer.connect(&ticket).await.unwrap();

    assert_eq!(
        cast.on_phone.next_message().await,
        Some(ScreenMessage::Released)
    );
    assert_playing_elsewhere(&viewer.save_position(&phone_ticket, 70).await);
    assert_eq!(tv.next_message().await, Some(go_on_with(&shown)));
    // The Remote shows what was cast until the TV says what it shows
    let session = viewer.session().await.unwrap();
    assert_eq!(session.screen, ticket.screen);
    assert_eq!(session.playing.media_file_id, shown.media_file_id);
    assert_eq!(session.playing.audio_track_id, shown.tracks.audio_track_id);

    // The TV then moves on by itself
    show(&tv, viewer.media_files[0]).await;
    viewer.move_on(&ticket).await.unwrap();
    show(&tv, viewer.media_files[1]).await;
    let session = viewer.session().await.unwrap();
    assert_eq!(session.playing.media_file_id, viewer.media_files[1]);
}

#[database_test]
async fn shows_what_was_cast_even_when_the_player_isnt_connected(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let Cast { viewer, on_phone } = Cast::new(&db).await;
    drop(on_phone);
    let shown = support::shown(viewer.media_files[0], 60).snapshot;
    let ticket = playback_sessions::prepare_cast(
        &viewer.context,
        &viewer.user,
        viewer.session.id(),
        phone().id,
        "Living Room".to_owned(),
        shown,
    )
    .await
    .unwrap();

    let _tv = viewer.connect(&ticket).await.unwrap();

    let remote = viewer.screen_on_remote().await;
    assert_eq!(remote.as_deref(), Some("Living Room"));
}

#[database_test]
async fn tells_the_tv_again_when_it_lost_its_first_connection(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let cast = Cast::new(&db).await;
    let shown = cast.snapshot().await;
    let ticket = cast.prepare(shown.clone()).await.unwrap();
    let viewer = &cast.viewer;

    drop(viewer.connect(&ticket).await.unwrap());
    let mut tv = viewer.connect(&ticket).await.unwrap();
    assert_eq!(tv.next_message().await, Some(go_on_with(&shown)));

    // Not once it says what it shows
    show(&tv, viewer.media_files[0]).await;
    let mut tv = viewer.connect(&ticket).await.unwrap();
    assert_eq!(tv.next_message().now_or_never(), None);
}

#[database_test]
async fn refuses_a_tv_that_comes_too_late(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut cast = Cast::new(&db).await;
    let shown = cast.snapshot().await;

    let ticket = cast.prepare(shown.clone()).await.unwrap();
    // The clock only stops meanwhile, as the database's timeouts would otherwise run out at once
    time::pause();
    time::advance(Duration::from_secs(30)).await;
    time::resume();
    assert!(cast.viewer.connect(&ticket).await.is_none());
    let phone_still_plays = cast.viewer.ticket(phone());
    cast.viewer
        .save_position(&phone_still_plays, 60)
        .await
        .unwrap();
    assert_eq!(cast.on_phone.next_message().now_or_never(), None);

    let ticket = cast.prepare(shown).await.unwrap();
    cast.viewer
        .watch_here(laptop(), cast.viewer.media_files[0])
        .await;
    assert!(cast.viewer.connect(&ticket).await.is_none());
}

#[database_test]
async fn refuses_a_tv_once_the_player_was_stopped(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let cast = Cast::new(&db).await;
    let shown = cast.snapshot().await;
    let ticket = cast.prepare(shown.clone()).await.unwrap();

    cast.viewer.control(ScreenCommand::Stop).unwrap();

    assert!(cast.viewer.connect(&ticket).await.is_none());
    assert_playing_elsewhere(&cast.prepare(shown).await);
}

#[database_test]
async fn refuses_a_tv_once_the_user_plays_something_else(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut cast = Cast::new(&db).await;
    let second = cast.viewer.media_files[1];
    let ticket = cast.prepare(cast.snapshot().await).await.unwrap();

    // It plays on the phone that casts, as the TV isn't there yet
    assert!(cast.viewer.play(laptop(), second).await.is_none());

    assert!(cast.viewer.connect(&ticket).await.is_none());
    assert_eq!(
        cast.on_phone.next_message().await,
        Some(open_message(second))
    );
    assert_eq!(cast.on_phone.next_message().now_or_never(), None);
}

#[database_test]
async fn a_tv_that_lost_its_first_connection_opens_what_was_played_last(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let cast = Cast::new(&db).await;
    let viewer = &cast.viewer;
    let second = viewer.media_files[1];
    let ticket = cast.prepare(cast.snapshot().await).await.unwrap();
    let tv = viewer.connect(&ticket).await.unwrap();

    assert!(viewer.play(laptop(), second).await.is_none());
    drop(tv);
    let mut tv = viewer.connect(&ticket).await.unwrap();

    assert_eq!(tv.next_message().await, Some(open_message(second)));
    assert_eq!(tv.next_message().now_or_never(), None);
}

#[database_test]
async fn forgets_the_cast_of_a_stopped_tv(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let cast = Cast::new(&db).await;
    let viewer = &cast.viewer;
    let ticket = cast.prepare(cast.snapshot().await).await.unwrap();
    let _tv = viewer.connect(&ticket).await.unwrap();

    viewer.control(ScreenCommand::Stop).unwrap();
    viewer
        .play(ticket.screen.clone(), viewer.media_files[1])
        .await
        .unwrap();
    let mut tv = viewer.connect(&ticket).await.unwrap();

    assert_eq!(tv.next_message().now_or_never(), None);
    assert_eq!(viewer.session().await, None);
}

#[database_test]
async fn refuses_to_cast_what_doesnt_play_or_plays_elsewhere(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let cast = Cast::new(&db).await;
    let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
    let unmatched = support::create_media_file(&db, source_id, "Other.mkv").await;

    let of_no_media = cast.prepare(support::shown(unmatched, 60).snapshot).await;
    let shown = cast.snapshot().await;
    cast.viewer
        .watch_here(laptop(), cast.viewer.media_files[0])
        .await;
    let playing_elsewhere = cast.prepare(shown).await;

    assert!(
        matches!(of_no_media, Err(ScreenError::NotFound)),
        "{of_no_media:?}"
    );
    assert_playing_elsewhere(&playing_elsewhere);
}

#[database_test]
async fn a_cast_tv_comes_back_however_long_after(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut cast = Cast::new(&db).await;
    let ticket = cast.prepare(cast.snapshot().await).await.unwrap();
    let tv = cast.viewer.connect(&ticket).await.unwrap();
    show(&tv, cast.viewer.media_files[0]).await;
    drop(tv);

    cast.viewer.context.screens = Screens::new(cast.viewer.context.changes.clone());
    let tv = cast.viewer.connect(&ticket).await.unwrap();
    show(&tv, cast.viewer.media_files[0]).await;

    let remote = cast.viewer.screen_on_remote().await;
    assert_eq!(remote.as_deref(), Some("Living Room"));
}

#[database_test]
async fn a_tv_reports_its_errors_and_goes_on(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let cast = Cast::new(&db).await;
    let ticket = cast.prepare(cast.snapshot().await).await.unwrap();
    let tv = cast.viewer.connect(&ticket).await.unwrap();

    for is_fatal in [false, true] {
        let failure = ScreenReport::Failed {
            error: "905 LOAD_FAILED 1001".to_owned(),
            is_fatal,
        };
        assert!(tv.handle_report(failure).await.unwrap());
    }
    assert!(cast.viewer.session().await.is_some());
}

#[database_test]
async fn a_cast_doesnt_interrupt_watching_now(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let cast = Cast::new(&db).await;
    let grace = support::create_user(&db, "grace").await;
    let ticket = cast.prepare(cast.snapshot().await).await.unwrap();
    let mut changes = Box::pin(cast.viewer.context.changes.subscribe(&grace));

    let tv = cast.viewer.connect(&ticket).await.unwrap();
    show(&tv, cast.viewer.media_files[0]).await;

    let told = changes.next().now_or_never();
    assert_ne!(told, Some(Some(Change::WatchingNow)));
}
