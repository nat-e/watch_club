//! The connection of a Player in a browser: when it can have one, and what the Remote sees of it.

use std::time::Duration;

use futures_util::{FutureExt as _, StreamExt as _};
use sqlx::PgPool;
use watch_club::{
    AppContext,
    changes::Change,
    db::Pool,
    domain::{
        accounts::{
            preferences::{self, UserPreferences},
            sessions::{self, SessionToken},
            users::CurrentUser,
        },
        library::media_files::MediaFileId,
        playback::StartFrom,
        playback_sessions::{
            self, PlayerConnection, PlayerReport, PlayerSignal, PlayerSnapshot, RemoteCommand,
            ScreenPlayback, TvConnection, TvSignal,
        },
    },
};
use watch_club_test_macros::database_test;

use super::{add_text_track, create_movie, current_screen, next_state, screen};
use crate::support::{self, LAPTOP, PASSWORD, PHONE};

/// A User who plays a Movie on their laptop.
struct OnLaptop {
    context: AppContext,
    user: CurrentUser,
    session: SessionToken,
    media_file_id: MediaFileId,
}

impl OnLaptop {
    async fn new(db: &Pool) -> Self {
        let context = support::app_context(db).await;
        support::create_user(db, "ada").await;
        let (user, session) = sessions::sign_in(&context, "ada", PASSWORD.into())
            .await
            .unwrap();
        let (_, media_file_id) = create_movie(db).await;
        support::create_tracks(db, media_file_id, 1080, &["en"], &["en"]).await;
        let on_laptop = Self {
            context,
            user,
            session,
            media_file_id,
        };
        on_laptop.play_on(LAPTOP).await;
        on_laptop
    }

    async fn play_on(&self, player: &str) {
        playback_sessions::play(
            &self.context,
            &self.user,
            screen(player),
            self.media_file_id,
            StartFrom::LastPosition,
        )
        .await
        .unwrap();
    }

    /// Connects the Player that has the ID of the laptop's.
    async fn connect(&self) -> Option<PlayerConnection> {
        PlayerConnection::open(
            self.context.clone(),
            self.session.id(),
            self.user.id,
            screen(LAPTOP),
        )
        .await
        .unwrap()
    }

    /// Returns what the Player shows: the Movie, paused after a minute.
    fn shown(&self) -> PlayerSnapshot {
        PlayerSnapshot {
            media_file_id: self.media_file_id,
            position: Duration::from_mins(1),
            is_paused: true,
            tracks: None,
            quality: None,
        }
    }

    /// Returns the Player's report of `shown`.
    fn report(&self) -> PlayerReport {
        PlayerReport::Shown {
            screen_name: "Chrome on Mac".to_owned(),
            shown: self.shown(),
        }
    }

    async fn player_on_remote(&self) -> Option<ScreenPlayback> {
        playback_sessions::get_playback_session(&self.context, &self.user)
            .await
            .unwrap()
            .and_then(|session| session.player)
    }
}

#[database_test]
async fn stays_on_the_remote_as_it_connects_again(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let on_laptop = OnLaptop::new(&db).await;
    let mut first = on_laptop.connect().await.unwrap();
    assert!(first.handle_report(on_laptop.report()).await.unwrap());
    let mut changes = Box::pin(on_laptop.context.changes.subscribe(&on_laptop.user));

    // Before the server hears that the first connection is lost
    let second = on_laptop.connect().await.unwrap();
    assert_eq!(first.next_signal().await, None);
    drop(first);

    let on_remote = on_laptop.player_on_remote().await.unwrap();
    assert_eq!(on_remote.screen_name, "Chrome on Mac");
    assert_eq!(changes.next().now_or_never(), None);

    // Before it reports
    drop(second);

    assert_eq!(on_laptop.player_on_remote().await, None);
    assert_eq!(
        changes.next().now_or_never(),
        Some(Some(Change::PlaybackSession))
    );
}

#[database_test]
async fn keeps_its_newer_connection_when_the_older_one_opens_late(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let on_laptop = OnLaptop::new(&db).await;

    // It still waits for the database as the Player, which gave up on it, connects again
    let mut older = Box::pin(on_laptop.connect());
    assert!((&mut older).now_or_never().is_none());
    let mut newer = on_laptop.connect().await.unwrap();
    let older = older.await;

    // The database can answer the older one before the newer one connects, which then replaces it
    if let Some(mut older) = older {
        assert_eq!(older.next_signal().now_or_never(), Some(None));
    }
    assert_eq!(newer.next_signal().now_or_never(), None);
    assert!(newer.handle_report(on_laptop.report()).await.unwrap());
    assert!(on_laptop.player_on_remote().await.is_some());
}

#[database_test]
async fn follows_no_report_once_it_lost_the_session_or_signed_out(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let on_laptop = OnLaptop::new(&db).await;

    let connection = on_laptop.connect().await.unwrap();
    on_laptop.play_on(PHONE).await;
    assert!(!connection.handle_report(on_laptop.report()).await.unwrap());

    on_laptop.play_on(LAPTOP).await;
    assert_eq!(on_laptop.player_on_remote().await, None);
    assert!(connection.handle_report(PlayerReport::Pong).await.unwrap());
    sessions::sign_out(&on_laptop.context, &on_laptop.session)
        .await
        .unwrap();
    assert!(!connection.handle_report(on_laptop.report()).await.unwrap());

    assert_eq!(on_laptop.player_on_remote().await, None);
}

#[database_test]
async fn cant_take_the_place_of_the_tv(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let on_laptop = OnLaptop::new(&db).await;
    let ticket = playback_sessions::prepare_cast(
        &on_laptop.context,
        &on_laptop.user,
        on_laptop.session.id(),
        screen(LAPTOP),
        "Living Room".to_owned(),
        on_laptop.shown(),
    )
    .await
    .unwrap();
    let mut tv = TvConnection::open(on_laptop.context.clone(), ticket)
        .await
        .unwrap();
    next_state(&mut tv).await;
    let tv_screen_id = current_screen(&on_laptop.context, &on_laptop.user)
        .await
        .unwrap();

    let refused = PlayerConnection::open(
        on_laptop.context.clone(),
        on_laptop.session.id(),
        on_laptop.user.id,
        tv_screen_id,
    )
    .await
    .unwrap();

    assert!(refused.is_none());
    let session = playback_sessions::get_playback_session(&on_laptop.context, &on_laptop.user)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(session.tv.unwrap().screen_name, "Living Room");
    playback_sessions::control_screen(&on_laptop.context, &on_laptop.user, RemoteCommand::Play)
        .await
        .unwrap();
    assert_eq!(tv.next_signal().await, Some(TvSignal::Play));
}

#[database_test]
async fn hears_the_choice_in_place_of_a_text_track_it_replaced(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut on_laptop = OnLaptop::new(&db).await;
    let mut connection = on_laptop.connect().await.unwrap();
    connection.handle_report(on_laptop.report()).await.unwrap();
    let regular = on_laptop.player_on_remote().await.unwrap().text_tracks[0].id;
    let sdh = add_text_track(&db, on_laptop.media_file_id, "subrip", "en", true).await;
    let prefers_sdh = UserPreferences {
        prefers_sdh: true,
        ..on_laptop.user.preferences.clone()
    };
    on_laptop.user = preferences::save(&on_laptop.context, on_laptop.user.id, &prefers_sdh)
        .await
        .unwrap();
    assert_eq!(
        connection.next_signal().await,
        Some(PlayerSignal::SessionChanged)
    );

    // From a Remote that still shows the old choices
    for (picked, heard) in [(Some(regular), Some(sdh)), (None, None)] {
        let command = RemoteCommand::PickSubtitles { track_id: picked };
        playback_sessions::control_screen(&on_laptop.context, &on_laptop.user, command)
            .await
            .unwrap();
        assert_eq!(
            connection.next_signal().await,
            Some(PlayerSignal::Command(RemoteCommand::PickSubtitles {
                track_id: heard
            }))
        );
    }
}
