//! Playback Sessions, through `domain::playback_sessions`: which Screen has a User's, where Play plays,
//! and what the server refuses from the others. Every video plays for 2 hours.

mod casting;
mod connection;
mod watching_now;

use std::time::Duration;

use futures_util::FutureExt as _;
use sqlx::PgPool;
use watch_club::{
    AppContext,
    db::Pool,
    domain::{
        accounts::{
            sessions::{self, SessionToken},
            users::CurrentUser,
        },
        contents::{ContentType, MediaId, MediaType},
        library::media_files::MediaFileId,
        playback::{self, GetPlaybackError, LastPlaying, Playback, PlayingTracks, StartFrom},
        playback_sessions::{
            self, NoScreen, PlayOutcome, PlaybackSession, Screen, ScreenCommand, ScreenConnection,
            ScreenError, ScreenKind, ScreenMessage, ScreenReport, ScreenTicket, Screens,
        },
        watch_progress,
    },
};
use watch_club_test_macros::database_test;

use crate::support::{self, LAPTOP, PASSWORD, PHONE};

/// A User with two Episodes to watch, each in a video of its own, in English and in French.
struct Viewer {
    context: AppContext,
    user: CurrentUser,
    session: SessionToken,
    episodes: Vec<MediaId>,
    media_files: Vec<MediaFileId>,
}

impl Viewer {
    async fn new(db: &Pool) -> Self {
        let context = support::app_context(db).await;
        support::create_user(db, "ada").await;
        let (user, session) = sessions::sign_in(&context, "ada", PASSWORD.into())
            .await
            .unwrap();
        let tv_show =
            support::create_content(db, ContentType::TvShow, "9000002", "Example Show", None).await;
        let episodes = support::add_released_season(db, tv_show, 2).await;
        let source_id = support::create_filesystem_source(db, MediaType::TvShowEpisode).await;
        let mut media_files = Vec::new();
        for (index, &episode) in episodes.iter().enumerate() {
            let path = format!("Example Show S01E0{}.mkv", index + 1);
            let media_file_id = support::create_media_file(db, source_id, &path).await;
            support::hold_part(db, media_file_id, episode, 1).await;
            support::create_tracks(db, media_file_id, 1080, &["en", "fr"], &["en", "fr"]).await;
            media_files.push(media_file_id);
        }
        Self {
            context,
            user,
            session,
            episodes,
            media_files,
        }
    }

    /// Returns the ticket of a Screen of the User that isn't a Chromecast.
    fn ticket(&self, screen: Screen) -> ScreenTicket {
        ScreenTicket {
            session_id: self.session.id(),
            screen,
            is_chromecast: false,
        }
    }

    async fn try_play(
        &self,
        screen: Screen,
        media_file_id: MediaFileId,
        take_over: bool,
    ) -> Result<PlayOutcome, GetPlaybackError> {
        let session_id = self.session.id();
        playback_sessions::play(
            &self.context,
            &self.user,
            session_id,
            screen,
            media_file_id,
            take_over,
        )
        .await
    }

    /// Presses Play on the Screen, and returns what it plays, or None when another one plays it.
    async fn play(&self, screen: Screen, media_file_id: MediaFileId) -> Option<Playback> {
        match self.try_play(screen, media_file_id, false).await.unwrap() {
            PlayOutcome::Here(playback, _) => Some(*playback),
            PlayOutcome::OnActiveScreen => None,
        }
    }

    /// Presses Watch here on the Screen.
    async fn watch_here(&self, screen: Screen, media_file_id: MediaFileId) -> Playback {
        match self.try_play(screen, media_file_id, true).await.unwrap() {
            PlayOutcome::Here(playback, _) => *playback,
            PlayOutcome::OnActiveScreen => panic!("it plays on the other Screen"),
        }
    }

    async fn connect(&self, ticket: &ScreenTicket) -> Option<ScreenConnection> {
        ScreenConnection::open(self.context.clone(), ticket.clone())
            .await
            .unwrap()
    }

    /// Plays the first Episode on the Screen, which connects and says it's a minute in.
    async fn watch_on(&self, screen: Screen) -> ScreenConnection {
        let first = self.media_files[0];
        self.play(screen.clone(), first).await.unwrap();
        let connection = self.connect(&self.ticket(screen)).await.unwrap();
        show(&connection, first).await;
        connection
    }

    async fn session(&self) -> Option<PlaybackSession> {
        playback_sessions::get_playback_session(&self.context, &self.user)
            .await
            .unwrap()
    }

    /// Returns the name of the Screen that the User's Remote controls.
    async fn screen_on_remote(&self) -> Option<String> {
        self.session().await.map(|session| session.screen.name)
    }

    fn control(&self, command: ScreenCommand) -> Result<(), NoScreen> {
        playback_sessions::control_screen(&self.context, &self.user, command)
    }

    async fn save_position(&self, ticket: &ScreenTicket, second: u64) -> Result<(), ScreenError> {
        playback_sessions::record_position(
            &self.context,
            self.user.id,
            ticket,
            self.media_files[0],
            Duration::from_secs(second),
        )
        .await
    }

    /// Has the Screen move to the second Episode by itself.
    async fn move_on(&self, ticket: &ScreenTicket) -> Result<Playback, ScreenError> {
        playback_sessions::open_media_file(
            &self.context,
            &self.user,
            ticket,
            self.media_files[1],
            StartFrom::Beginning,
            None,
        )
        .await
    }

    /// Returns the second that the User resumes the first Episode from.
    async fn resume_second(&self) -> Option<u64> {
        let mut transaction = self.context.db.begin().await.unwrap();
        watch_progress::last_played(&mut transaction, self.user.id, &self.episodes[..1])
            .await
            .unwrap()
            .map(|last_played| last_played.resume_point.position.as_secs())
    }
}

fn phone() -> Screen {
    support::a_screen(PHONE, ScreenKind::Phone)
}

fn laptop() -> Screen {
    support::a_screen(LAPTOP, ScreenKind::Browser)
}

/// Has the Screen say that it plays the Media File, a minute in.
async fn show(connection: &ScreenConnection, media_file_id: MediaFileId) {
    let report = ScreenReport::Shown(support::shown(media_file_id, 60));
    assert!(connection.handle_report(report).await.unwrap());
}

/// Returns the message that tells a Screen to play the Media File where the User stopped in it.
const fn open_message(media_file_id: MediaFileId) -> ScreenMessage {
    ScreenMessage::Command {
        command: ScreenCommand::Open {
            media_file_id,
            position: None,
            tracks: None,
            quality: None,
            is_paused: false,
        },
    }
}

fn assert_playing_elsewhere<T: std::fmt::Debug>(result: &Result<T, ScreenError>) {
    assert!(
        matches!(result, Err(ScreenError::PlayingElsewhere)),
        "{result:?}"
    );
}

#[database_test]
async fn plays_here_unless_another_screen_is_connected(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let viewer = Viewer::new(&db).await;
    let [first, second] = viewer.media_files[..] else {
        unreachable!("there are two Episodes");
    };

    // The phone plays, but isn't connected, as behind a proxy that blocks its socket
    assert!(viewer.play(phone(), first).await.is_some());
    assert!(viewer.play(laptop(), first).await.is_some());

    let mut on_phone = viewer.watch_on(phone()).await;
    assert!(viewer.play(laptop(), first).await.is_none());
    assert!(viewer.play(laptop(), second).await.is_none());
    // Nothing for what it already played
    assert_eq!(on_phone.next_message().await, Some(open_message(second)));

    // Its own Play stays on it
    assert!(viewer.play(phone(), second).await.is_some());
    drop(on_phone);
    assert!(viewer.play(laptop(), second).await.is_some());
}

#[database_test]
async fn plays_here_when_this_screen_connected_meanwhile(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let viewer = Viewer::new(&db).await;
    let [first, second] = viewer.media_files[..] else {
        unreachable!("there are two Episodes");
    };
    let _on_phone = viewer.watch_on(phone()).await;

    // It still waits for the database as the laptop takes the session from the phone
    let mut play = Box::pin(viewer.play(laptop(), second));
    assert!((&mut play).now_or_never().is_none());
    viewer.watch_here(laptop(), first).await;
    let mut on_laptop = viewer.connect(&viewer.ticket(laptop())).await.unwrap();

    assert!(play.await.is_some());
    assert_eq!(on_laptop.next_message().now_or_never(), None);
}

#[database_test]
async fn stops_nothing_for_a_file_that_cant_play(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let viewer = Viewer::new(&db).await;
    let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
    let unmatched = support::create_media_file(&db, source_id, "Unknown.mkv").await;
    let _on_phone = viewer.watch_on(phone()).await;

    for take_over in [false, true] {
        let refused = viewer.try_play(laptop(), unmatched, take_over).await;
        assert!(
            matches!(refused, Err(GetPlaybackError::NotInLibrary)),
            "{refused:?}"
        );
    }
    assert_eq!(viewer.screen_on_remote().await.as_deref(), Some("iPhone"));
}

#[database_test]
async fn goes_on_here_at_the_same_second_with_the_same_tracks(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let viewer = Viewer::new(&db).await;
    let first = viewer.media_files[0];
    let mut on_phone = viewer.watch_on(phone()).await;
    let offered = viewer.play(phone(), first).await.unwrap();
    let in_french = PlayingTracks {
        audio_track_id: Some(offered.audio_tracks[1].id),
        text_track_id: Some(offered.text_tracks[1].id),
    };
    assert_ne!(offered.starting_tracks, in_french);
    let mut shown = support::shown(first, 1800);
    shown.snapshot.is_paused = true;
    shown.snapshot.tracks = in_french;
    on_phone
        .handle_report(ScreenReport::Shown(shown))
        .await
        .unwrap();

    let here = viewer.watch_here(laptop(), first).await;

    assert_eq!(here.start, Duration::from_mins(30));
    assert_eq!(here.starting_tracks, in_french);
    assert_eq!(on_phone.next_message().await, Some(ScreenMessage::Released));
    assert_eq!(on_phone.next_message().await, None);
    assert_eq!(viewer.screen_on_remote().await, None);
}

#[database_test]
async fn a_screen_that_lost_the_session_changes_nothing(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let viewer = Viewer::new(&db).await;
    let phone_ticket = viewer.ticket(phone());
    let on_phone = viewer.watch_on(phone()).await;
    viewer.watch_here(laptop(), viewer.media_files[0]).await;
    let mut on_laptop = viewer.connect(&viewer.ticket(laptop())).await.unwrap();
    show(&on_laptop, viewer.media_files[0]).await;

    // Its video ends, and it hasn't heard yet: it neither starts the next Episode there nor here
    show(&on_phone, viewer.media_files[1]).await;
    assert_playing_elsewhere(&viewer.save_position(&phone_ticket, 7000).await);
    assert_playing_elsewhere(&viewer.move_on(&phone_ticket).await);
    assert!(viewer.connect(&phone_ticket).await.is_none());
    drop(on_phone);

    let session = viewer.session().await.unwrap();
    assert_eq!(session.screen, laptop());
    assert_eq!(session.playing.media_file_id, viewer.media_files[0]);
    assert_eq!(viewer.resume_second().await, None);
    viewer.control(ScreenCommand::Pause).unwrap();
    let told = on_laptop.next_message().await;
    let pause = ScreenCommand::Pause;
    assert_eq!(told, Some(ScreenMessage::Command { command: pause }));
}

#[database_test]
async fn a_stopped_screen_only_saves_where_it_stopped(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let viewer = Viewer::new(&db).await;
    let ticket = viewer.ticket(phone());
    let mut on_phone = viewer.watch_on(phone()).await;

    viewer.control(ScreenCommand::Stop).unwrap();

    assert_eq!(viewer.screen_on_remote().await, None);
    assert_eq!(viewer.control(ScreenCommand::Play), Err(NoScreen));
    let stop = ScreenCommand::Stop;
    let told = on_phone.next_message().await;
    assert_eq!(told, Some(ScreenMessage::Command { command: stop }));
    assert_eq!(on_phone.next_message().await, None);

    // A report on its way changes nothing, nor does a phone that was offline as it was stopped
    show(&on_phone, viewer.media_files[0]).await;
    assert_eq!(viewer.screen_on_remote().await, None);
    assert!(viewer.connect(&ticket).await.is_none());
    assert_playing_elsewhere(&viewer.move_on(&ticket).await);
    viewer.save_position(&ticket, 1800).await.unwrap();
    assert_eq!(viewer.resume_second().await, Some(1800));

    // A Play right away plays there, and then the phone's position is out of date
    let on_laptop = viewer.play(laptop(), viewer.media_files[0]).await.unwrap();
    assert_eq!(on_laptop.start, Duration::from_mins(30));
    assert_playing_elsewhere(&viewer.save_position(&ticket, 10).await);
}

#[database_test]
async fn a_stopped_screen_can_play_again(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let viewer = Viewer::new(&db).await;
    let on_phone = viewer.watch_on(phone()).await;
    viewer.control(ScreenCommand::Stop).unwrap();
    drop(on_phone);

    let _on_phone = viewer.watch_on(phone()).await;

    assert_eq!(viewer.screen_on_remote().await.as_deref(), Some("iPhone"));
}

#[database_test]
async fn the_first_screen_back_after_a_restart_has_the_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut viewer = Viewer::new(&db).await;
    let _on_phone = viewer.watch_on(phone()).await;

    // By its socket, or by a request when that's blocked
    viewer.context.screens = Screens::new(viewer.context.changes.clone());
    let back = viewer.connect(&viewer.ticket(phone())).await.unwrap();
    show(&back, viewer.media_files[0]).await;
    assert_eq!(viewer.screen_on_remote().await.as_deref(), Some("iPhone"));
    assert_playing_elsewhere(&viewer.save_position(&viewer.ticket(laptop()), 1800).await);

    viewer.context.screens = Screens::new(viewer.context.changes.clone());
    viewer
        .save_position(&viewer.ticket(laptop()), 1800)
        .await
        .unwrap();
    assert!(viewer.connect(&viewer.ticket(phone())).await.is_none());
}

#[database_test]
async fn moves_on_in_the_languages_that_played(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let viewer = Viewer::new(&db).await;
    let first = viewer.play(phone(), viewer.media_files[0]).await.unwrap();
    let last_playing = LastPlaying {
        media_file_id: viewer.media_files[0],
        tracks: PlayingTracks {
            audio_track_id: Some(first.audio_tracks[1].id),
            text_track_id: Some(first.text_tracks[0].id),
        },
    };

    let next = playback_sessions::open_media_file(
        &viewer.context,
        &viewer.user,
        &viewer.ticket(phone()),
        viewer.media_files[1],
        StartFrom::Beginning,
        Some(last_playing),
    )
    .await
    .unwrap();

    assert_eq!(next.start, Duration::ZERO);
    assert_eq!(
        next.starting_tracks,
        PlayingTracks {
            audio_track_id: Some(next.audio_tracks[1].id),
            text_track_id: Some(next.text_tracks[0].id),
        }
    );
}

#[database_test]
async fn refuses_to_move_to_a_file_that_is_gone(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let viewer = Viewer::new(&db).await;
    viewer.play(phone(), viewer.media_files[0]).await.unwrap();
    sqlx::query!(
        "DELETE FROM media_files WHERE id = $1",
        viewer.media_files[1] as MediaFileId,
    )
    .execute(&db)
    .await
    .unwrap();

    let refused = viewer.move_on(&viewer.ticket(phone())).await;

    assert!(matches!(refused, Err(ScreenError::NotFound)), "{refused:?}");
}

#[database_test]
async fn lists_what_plays_next_on_the_screen(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let viewer = Viewer::new(&db).await;
    let up_next = async || {
        playback_sessions::list_up_next(&viewer.context, &viewer.user)
            .await
            .unwrap()
    };

    assert_eq!(up_next().await, []);
    let _on_phone = viewer.watch_on(phone()).await;
    let items = up_next().await;

    let next = playback::list_next_media_files(
        &db,
        viewer.media_files[0],
        viewer.user.preferences.locale,
        10,
    )
    .await
    .unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].media_file_id, next[0].media_file_id);
}
