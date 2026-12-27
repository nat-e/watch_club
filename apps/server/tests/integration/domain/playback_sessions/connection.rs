//! A Screen's connection, the same for each kind of Screen.

use std::time::Duration;

use futures_util::{FutureExt as _, StreamExt as _};
use sqlx::PgPool;
use watch_club::{
    changes::Change,
    domain::{
        accounts::{sessions, users},
        library::media_files::MediaFileId,
        playback::{QualityChoice, TrackChoice},
        playback_sessions::{
            self, NoScreen, Screen, ScreenCommand, ScreenKind, ScreenMessage, ScreenReport,
        },
    },
};
use watch_club_test_macros::database_test;

use super::{Viewer, laptop, phone, show};
use crate::support::{self, PASSWORD, PHONE};

/// Returns a Screen of each kind, with one ID: a test tries them one after the other.
fn screens_of_each_kind() -> [Screen; 3] {
    [ScreenKind::Browser, ScreenKind::Phone, ScreenKind::Tv]
        .map(|kind| support::a_screen(PHONE, kind))
}

const fn command(command: ScreenCommand) -> ScreenMessage {
    ScreenMessage::Command { command }
}

#[database_test]
async fn shows_exactly_what_the_screen_reports(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let viewer = Viewer::new(&db).await;
    let first = viewer.media_files[0];

    for screen in screens_of_each_kind() {
        let offered = viewer.play(screen.clone(), first).await.unwrap();
        let connection = viewer
            .connect(&viewer.ticket(screen.clone()))
            .await
            .unwrap();
        // Nothing to control until it says what it shows
        assert_eq!(viewer.session().await, None);
        let mut changes = Box::pin(viewer.context.changes.subscribe(&viewer.user));

        let mut shown = support::shown(first, 90);
        shown.snapshot.is_paused = true;
        shown.snapshot.tracks = offered.starting_tracks;
        shown.snapshot.quality = Some("720p".to_owned());
        shown.audio_tracks.clone_from(&offered.audio_tracks);
        // This Screen can't show any, nor play the others
        shown.text_tracks = Vec::<TrackChoice>::new();
        shown.qualities = vec![QualityChoice {
            name: "720p".to_owned(),
            height: 720,
        }];
        let report = ScreenReport::Shown(shown.clone());
        assert!(connection.handle_report(report).await.unwrap());

        assert_eq!(
            changes.next().now_or_never(),
            Some(Some(Change::PlaybackSession))
        );
        let session = viewer.session().await.unwrap();
        assert_eq!(session.screen, screen);
        let playing = session.playing;
        assert_eq!(playing.media_file_id, first);
        assert_eq!(playing.content.title, "Example Show");
        assert!((playing.position_seconds - 90.0).abs() < f64::EPSILON);
        assert!(playing.is_paused);
        assert_eq!(playing.audio_tracks, shown.audio_tracks);
        assert_eq!(
            playing.audio_track_id,
            offered.starting_tracks.audio_track_id
        );
        assert_eq!(playing.text_tracks, []);
        assert_eq!(playing.qualities, shown.qualities);
        assert_eq!(playing.quality.as_deref(), Some("720p"));
    }
}

#[database_test]
async fn moves_the_position_on_between_two_reports(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let viewer = Viewer::new(&db).await;
    let connection = viewer.watch_on(phone()).await;

    let position = async || viewer.session().await.unwrap().playing.position_seconds;
    let a_minute_in = position().await;
    // The end of its 2 hours, where it stays
    let shown = support::shown(viewer.media_files[0], 7200);
    connection
        .handle_report(ScreenReport::Shown(shown))
        .await
        .unwrap();
    let at_the_end = position().await;

    assert!(a_minute_in > 60.0 && a_minute_in < 120.0, "{a_minute_in}");
    assert!((at_the_end - 7200.0).abs() < f64::EPSILON, "{at_the_end}");
}

#[database_test]
async fn hands_every_command_to_the_screen(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let viewer = Viewer::new(&db).await;

    for screen in screens_of_each_kind() {
        let offered = viewer
            .play(screen.clone(), viewer.media_files[0])
            .await
            .unwrap();
        let mut connection = viewer.watch_on(screen).await;

        for sent in [
            ScreenCommand::Play,
            ScreenCommand::Pause,
            ScreenCommand::Seek {
                position: Duration::from_millis(90_500),
            },
            ScreenCommand::PickAudio {
                track_id: offered.audio_tracks[1].id,
            },
            ScreenCommand::PickSubtitles { track_id: None },
            ScreenCommand::PickQuality {
                quality: Some("720p".to_owned()),
            },
        ] {
            viewer.control(sent.clone()).unwrap();
            assert_eq!(connection.next_message().await, Some(command(sent)));
        }
    }
}

#[database_test]
async fn is_out_of_reach_of_the_other_users(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let viewer = Viewer::new(&db).await;
    let grace = support::create_user(&db, "grace").await;
    let mut on_phone = viewer.watch_on(phone()).await;
    let mut graces_changes = Box::pin(viewer.context.changes.subscribe(&grace));

    show(&on_phone, viewer.media_files[0]).await;
    let context = &viewer.context;
    let by_grace = playback_sessions::control_screen(context, &grace, ScreenCommand::Pause);
    let seen_by_grace = playback_sessions::get_playback_session(context, &grace).await;
    // Even with the ID of Ada's phone
    let _graces_screen = support::watch(context, &grace, viewer.media_files[0]).await;

    assert_eq!(by_grace, Err(NoScreen));
    assert_eq!(seen_by_grace.unwrap(), None);
    assert_ne!(
        graces_changes.next().now_or_never(),
        Some(Some(Change::PlaybackSession))
    );
    assert_eq!(on_phone.next_message().now_or_never(), None);
    assert_eq!(viewer.screen_on_remote().await.as_deref(), Some("iPhone"));
}

#[database_test]
async fn shows_nowhere_while_it_isnt_connected(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let viewer = Viewer::new(&db).await;
    let ticket = viewer.ticket(phone());
    let on_phone = viewer.watch_on(phone()).await;
    let mut changes = Box::pin(viewer.context.changes.subscribe(&viewer.user));

    // A phone that locks
    drop(on_phone);

    assert_eq!(
        changes.next().now_or_never(),
        Some(Some(Change::WatchingNow))
    );
    assert_eq!(
        changes.next().now_or_never(),
        Some(Some(Change::PlaybackSession))
    );
    assert_eq!(viewer.session().await, None);
    assert_eq!(viewer.control(ScreenCommand::Play), Err(NoScreen));

    // No other Screen takes its session meanwhile without a Play, such as a laptop that wakes up
    assert!(viewer.connect(&viewer.ticket(laptop())).await.is_none());
    let back = viewer.connect(&ticket).await.unwrap();
    show(&back, viewer.media_files[0]).await;
    assert_eq!(viewer.screen_on_remote().await.as_deref(), Some("iPhone"));
}

#[database_test]
async fn stops_the_older_connection_of_the_same_screen(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let viewer = Viewer::new(&db).await;
    let ticket = viewer.ticket(laptop());
    let mut tab = viewer.watch_on(laptop()).await;
    let mut changes = Box::pin(viewer.context.changes.subscribe(&viewer.user));

    let mut duplicated_tab = viewer.connect(&ticket).await.unwrap();

    assert_eq!(tab.next_message().await, Some(ScreenMessage::Released));
    assert_eq!(tab.next_message().await, None);
    // The Remote doesn't lose it meanwhile
    drop(tab);
    assert_eq!(changes.next().now_or_never(), None);
    assert!(viewer.session().await.is_some());
    assert_eq!(duplicated_tab.next_message().now_or_never(), None);
}

#[database_test]
async fn keeps_its_newer_connection_when_the_older_one_opens_late(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let viewer = Viewer::new(&db).await;
    let ticket = viewer.ticket(phone());
    viewer.play(phone(), viewer.media_files[0]).await;

    // It still waits for the database as the Screen, which gave up on it, connects again
    let mut older = Box::pin(viewer.connect(&ticket));
    assert!((&mut older).now_or_never().is_none());
    let mut newer = viewer.connect(&ticket).await.unwrap();

    assert!(older.await.is_none());
    assert_eq!(newer.next_message().now_or_never(), None);
    show(&newer, viewer.media_files[0]).await;
    assert!(viewer.session().await.is_some());
}

#[database_test]
async fn ends_at_the_next_report_once_its_device_signs_out(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut viewer = Viewer::new(&db).await;

    for screen in screens_of_each_kind() {
        let connection = viewer.watch_on(screen.clone()).await;

        sessions::sign_out(&viewer.context, &viewer.session)
            .await
            .unwrap();

        assert!(!connection.handle_report(ScreenReport::Pong).await.unwrap());
        drop(connection);
        assert_eq!(viewer.session().await, None);
        assert!(viewer.connect(&viewer.ticket(screen)).await.is_none());
        let signed_in = sessions::sign_in(&viewer.context, "ada", PASSWORD.into()).await;
        (_, viewer.session) = signed_in.unwrap();
    }
}

#[database_test]
async fn ends_at_the_next_report_once_its_user_is_deleted(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let viewer = Viewer::new(&db).await;
    let connection = viewer.watch_on(phone()).await;

    users::delete(&viewer.context, viewer.user.id)
        .await
        .unwrap();

    assert!(!connection.handle_report(ScreenReport::Pong).await.unwrap());
}

#[database_test]
async fn shows_nothing_once_its_media_file_is_gone(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let viewer = Viewer::new(&db).await;
    let _connection = viewer.watch_on(phone()).await;

    sqlx::query!(
        "DELETE FROM media_files WHERE id = $1",
        viewer.media_files[0] as MediaFileId,
    )
    .execute(&db)
    .await
    .unwrap();

    assert_eq!(viewer.session().await, None);
}

#[database_test]
async fn offers_the_forced_subtitles_of_the_audio_that_the_screen_reports(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let viewer = Viewer::new(&db).await;
    let first = viewer.media_files[0];
    let offered = viewer.play(phone(), first).await.unwrap();
    support::mark_as_forced(&db, &offered.text_tracks[1].id.to_string()).await;
    let offered = viewer.play(phone(), first).await.unwrap();
    let forced = offered.audio_tracks[1].forced_text_track.clone();
    assert!(forced.is_some());

    let connection = viewer.connect(&viewer.ticket(phone())).await.unwrap();
    let mut shown = support::shown(first, 60);
    shown.audio_tracks.clone_from(&offered.audio_tracks);
    connection
        .handle_report(ScreenReport::Shown(shown))
        .await
        .unwrap();

    let playing = viewer.session().await.unwrap().playing;
    assert_eq!(playing.audio_tracks[1].forced_text_track, forced);
}
