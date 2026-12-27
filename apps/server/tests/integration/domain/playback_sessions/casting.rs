//! Casting: which TV gets a User's Playback Session, and when.

use std::time::Duration;

use futures_util::{FutureExt as _, StreamExt as _};
use jiff::SignedDuration;
use sqlx::PgPool;
use watch_club::{
    AppContext,
    changes::Change,
    db::Pool,
    domain::{
        accounts::{
            preferences::{self, UserPreferences},
            sessions::{self, SessionToken},
            users::{CurrentUser, UserId},
        },
        library::media_files::MediaFileId,
        playback::{self, PlayingTracks, StartFrom, StreamChoices},
        playback_sessions::{
            self, ConnectedScreens, OpenTvError, PlayedOn, PlayerReportError, PlayerSnapshot,
            ScreenPlayback, TvConnection, TvTicket,
        },
    },
};
use watch_club_test_macros::database_test;

use super::{
    add_text_track, create_movie, current_screen, next_playback, next_state, screen, track_names,
};
use crate::support::{self, LAPTOP, PASSWORD, PHONE};

/// A User who watches a Movie on their phone, 60 seconds in, and casts it.
struct Cast {
    context: AppContext,
    user: CurrentUser,
    session: SessionToken,
    media_file_id: MediaFileId,
}

impl Cast {
    async fn new(db: &Pool) -> Self {
        let context = support::app_context(db).await;
        support::create_user(db, "ada").await;
        let (user, session) = sessions::sign_in(&context, "ada", PASSWORD.into())
            .await
            .unwrap();
        let (_, media_file_id) = create_movie(db).await;
        support::create_tracks(db, media_file_id, 1080, &["en", "fr"], &["en", "fr"]).await;

        let cast = Self {
            context,
            user,
            session,
            media_file_id,
        };
        cast.play_on(PHONE).await;
        cast
    }

    /// Plays the Movie as the Player with this ID.
    async fn play_on(&self, player: &str) -> PlayedOn {
        playback_sessions::play(
            &self.context,
            &self.user,
            screen(player),
            self.media_file_id,
            StartFrom::LastPosition,
        )
        .await
        .unwrap()
    }

    /// What the phone shows when it doesn't know its tracks.
    fn snapshot(&self) -> PlayerSnapshot {
        PlayerSnapshot {
            media_file_id: self.media_file_id,
            position: Duration::from_mins(1),
            is_paused: true,
            tracks: None,
            quality: None,
        }
    }

    async fn prepare(&self, shown: PlayerSnapshot) -> Result<TvTicket, PlayerReportError> {
        playback_sessions::prepare_cast(
            &self.context,
            &self.user,
            self.session.id(),
            screen(PHONE),
            "Living Room".to_owned(),
            shown,
        )
        .await
    }

    async fn open(&self, ticket: &TvTicket) -> Result<TvConnection, OpenTvError> {
        TvConnection::open(self.context.clone(), ticket.clone()).await
    }

    async fn choices(&self) -> StreamChoices {
        let preferences = &self.user.preferences;
        playback::get_stream_choices(&self.context.db, self.media_file_id, preferences)
            .await
            .unwrap()
            .unwrap()
    }

    /// Returns what the Remote shows, or None when the User isn't on a TV.
    async fn shown_on_remote(&self) -> Option<ScreenPlayback> {
        playback_sessions::get_playback_session(&self.context, &self.user)
            .await
            .unwrap()
            .and_then(|session| session.tv)
    }

    /// Makes the TV's last report this old.
    async fn age_last_report(&self, seconds: f64) {
        sqlx::query!(
            r#"
            UPDATE playback_sessions
            SET position_updated_at = now() - make_interval(secs => $2)
            WHERE user_id = $1
            "#,
            self.user.id as UserId,
            seconds,
        )
        .execute(&self.context.db)
        .await
        .unwrap();
    }
}

#[database_test]
async fn goes_on_from_what_the_player_shows(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let cast = Cast::new(&db).await;
    let choices = cast.choices().await;
    let tracks = PlayingTracks {
        audio_track_id: Some(choices.audio_tracks[1].id),
        text_track_id: None,
    };
    let shown = PlayerSnapshot {
        tracks: Some(tracks),
        quality: Some("720p".to_owned()),
        ..cast.snapshot()
    };
    let mut changes = Box::pin(cast.context.changes.subscribe(&cast.user));

    let ticket = cast.prepare(shown).await.unwrap();

    // Nothing changes until the TV is there
    assert_eq!(changes.next().now_or_never(), None);
    assert_eq!(cast.shown_on_remote().await, None);
    playback_sessions::record_position(
        &cast.context,
        cast.user.id,
        screen(PHONE),
        cast.media_file_id,
        Duration::from_mins(1),
    )
    .await
    .unwrap();
    while changes.next().now_or_never().is_some() {}

    let mut tv = cast.open(&ticket).await.unwrap();
    let state = next_state(&mut tv).await;

    assert_eq!(
        changes.next().now_or_never(),
        Some(Some(Change::PlaybackSession))
    );
    assert_eq!(state.screen_name, "Living Room");
    assert_eq!(state.media_file_id, cast.media_file_id);
    assert!(state.is_paused);
    // Paused, so it stays there
    assert!((state.position_seconds - 60.0).abs() < f64::EPSILON);
    assert_eq!(state.audio_track_id, tracks.audio_track_id);
    assert_eq!(state.text_track_id, None);
    assert_eq!(state.quality.as_deref(), Some("720p"));
    assert_eq!(cast.shown_on_remote().await, Some(state));
}

#[database_test]
async fn starts_on_the_preferred_tracks_when_the_player_doesnt_know_its_own(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let cast = Cast::new(&db).await;
    let choices = cast.choices().await;

    let ticket = cast.prepare(cast.snapshot()).await.unwrap();
    let mut tv = cast.open(&ticket).await.unwrap();
    let state = next_state(&mut tv).await;

    // The file's own audio, which the User watches without subtitles
    assert_eq!(state.audio_track_id, Some(choices.audio_tracks[0].id));
    assert_eq!(state.text_track_id, None);
    assert_eq!(state.quality, None);
}

#[database_test]
async fn starts_on_the_sdh_track_when_the_player_still_shows_the_regular_one(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut cast = Cast::new(&db).await;
    add_text_track(&db, cast.media_file_id, "subrip", "en", true).await;
    let choices = cast.choices().await;
    let shown = PlayerSnapshot {
        tracks: Some(PlayingTracks {
            audio_track_id: Some(choices.audio_tracks[0].id),
            text_track_id: Some(choices.text_tracks[0].id),
        }),
        ..cast.snapshot()
    };
    let preferences = UserPreferences {
        prefers_sdh: true,
        ..cast.user.preferences.clone()
    };
    cast.user = preferences::save(&cast.context, cast.user.id, &preferences)
        .await
        .unwrap();

    let ticket = cast.prepare(shown).await.unwrap();
    let mut tv = cast.open(&ticket).await.unwrap();
    let state = next_state(&mut tv).await;

    assert_eq!(
        track_names(&state),
        (Some("English"), Some("English (SDH)"))
    );
}

#[database_test]
async fn starts_with_subtitles_off_when_the_player_says_it_shows_the_forced_ones(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let cast = Cast::new(&db).await;
    let forced = add_text_track(&db, cast.media_file_id, "subrip", "en", false).await;
    support::mark_as_forced(&db, &forced.to_string()).await;
    let choices = cast.choices().await;
    let shown = PlayerSnapshot {
        tracks: Some(PlayingTracks {
            audio_track_id: Some(choices.audio_tracks[0].id),
            text_track_id: Some(forced),
        }),
        ..cast.snapshot()
    };

    let ticket = cast.prepare(shown).await.unwrap();
    let mut tv = cast.open(&ticket).await.unwrap();
    let state = next_state(&mut tv).await;

    assert_eq!(state.text_track_id, None);
    // The TV shows them by itself
    let shown_while_off = state.audio_tracks[0].forced_text_track.as_ref();
    assert_eq!(shown_while_off.map(|track| track.id), Some(forced));
}

#[database_test]
async fn starts_on_the_preferred_audio_when_the_file_lacks_the_players(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let cast = Cast::new(&db).await;
    let choices = cast.choices().await;
    // A Text Track is no Audio Track
    let tracks = PlayingTracks {
        audio_track_id: Some(choices.text_tracks[0].id),
        text_track_id: None,
    };

    let ticket = cast
        .prepare(PlayerSnapshot {
            tracks: Some(tracks),
            ..cast.snapshot()
        })
        .await
        .unwrap();
    let mut tv = cast.open(&ticket).await.unwrap();
    let state = next_state(&mut tv).await;

    assert_eq!(state.audio_track_id, Some(choices.audio_tracks[0].id));
}

#[database_test]
async fn refuses_to_cast_what_the_player_doesnt_play(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let cast = Cast::new(&db).await;
    let other_source =
        support::create_filesystem_source(&db, watch_club::domain::contents::MediaType::Movie)
            .await;
    let unmatched = support::create_media_file(&db, other_source, "Other.mkv").await;

    let of_no_media = cast
        .prepare(PlayerSnapshot {
            media_file_id: unmatched,
            ..cast.snapshot()
        })
        .await;
    cast.play_on(LAPTOP).await;
    let playing_elsewhere = cast.prepare(cast.snapshot()).await;

    assert!(
        matches!(of_no_media, Err(PlayerReportError::NotFound)),
        "{of_no_media:?}"
    );
    assert!(
        matches!(playing_elsewhere, Err(PlayerReportError::PlayingElsewhere)),
        "{playing_elsewhere:?}"
    );
}

#[database_test]
async fn refuses_a_tv_that_comes_too_late(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let cast = Cast::new(&db).await;
    let ticket = cast.prepare(cast.snapshot()).await.unwrap();
    let mut old_ticket = ticket.clone();
    old_ticket.issued_at -= SignedDuration::from_secs(31);

    let too_old = cast.open(&old_ticket).await;
    cast.play_on(LAPTOP).await;
    let once_elsewhere = cast.open(&ticket).await;
    cast.play_on(PHONE).await;
    sessions::sign_out(&cast.context, &cast.session)
        .await
        .unwrap();
    let once_signed_out = cast.open(&ticket).await;

    for refused in [too_old, once_elsewhere, once_signed_out] {
        assert!(matches!(refused, Err(OpenTvError::Refused)), "{refused:?}");
    }
    assert_eq!(cast.shown_on_remote().await, None);
}

#[database_test]
async fn refuses_a_tv_once_what_was_cast_went_away(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let cast = Cast::new(&db).await;
    let ticket = cast.prepare(cast.snapshot()).await.unwrap();

    // Read again, a video gets new tracks
    sqlx::query!(
        "DELETE FROM audio_tracks WHERE media_file_id = $1",
        cast.media_file_id as MediaFileId,
    )
    .execute(&db)
    .await
    .unwrap();
    let without_its_audio = cast.open(&ticket).await;

    assert!(
        matches!(without_its_audio, Err(OpenTvError::Refused)),
        "{without_its_audio:?}"
    );
}

#[database_test]
async fn shows_a_report_later_than_the_read_where_it_says(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let cast = Cast::new(&db).await;
    let shown = PlayerSnapshot {
        position: Duration::ZERO,
        is_paused: false,
        ..cast.snapshot()
    };
    let ticket = cast.prepare(shown).await.unwrap();
    let _tv = cast.open(&ticket).await.unwrap();

    cast.age_last_report(-60.0).await;

    let shown = cast.shown_on_remote().await.unwrap();
    assert!(shown.position_seconds.abs() < f64::EPSILON);
}

#[database_test]
async fn leaves_one_screen_when_a_player_plays_while_the_tv_joins(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let cast = Cast::new(&db).await;

    for _ in 0..10 {
        cast.play_on(PHONE).await;
        let ticket = cast.prepare(cast.snapshot()).await.unwrap();

        let (opened, played_on) = tokio::join!(cast.open(&ticket), cast.play_on(LAPTOP));

        let is_on_tv = match opened {
            Ok(mut tv) => next_playback(&mut tv).await.is_some(),
            Err(error) => {
                assert!(matches!(error, OpenTvError::Refused), "{error:?}");
                false
            }
        };
        assert_eq!(is_on_tv, played_on.screen_id != screen(LAPTOP));
    }
}

#[database_test]
async fn lets_a_tv_come_back_within_2_minutes(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let cast = Cast::new(&db).await;
    let mut ticket = cast.prepare(cast.snapshot()).await.unwrap();
    let mut tv = cast.open(&ticket).await.unwrap();
    let state = next_state(&mut tv).await;
    // Long after the cast
    ticket.issued_at -= SignedDuration::from_hours(3);

    drop(tv);
    let while_away = cast.shown_on_remote().await;
    cast.age_last_report(110.0).await;
    let mut tv = cast.open(&ticket).await.unwrap();
    let state_once_back = next_state(&mut tv).await;
    drop(tv);
    cast.age_last_report(121.0).await;
    let too_late = cast.open(&ticket).await;

    assert_eq!(while_away, None);
    assert_eq!(state_once_back, state);
    assert!(
        matches!(too_late, Err(OpenTvError::Refused)),
        "{too_late:?}"
    );
}

#[database_test]
async fn lets_a_tv_come_back_after_the_server_restarts(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut cast = Cast::new(&db).await;
    let ticket = cast.prepare(cast.snapshot()).await.unwrap();
    let mut before = cast.open(&ticket).await.unwrap();
    let state = next_state(&mut before).await;

    // A new server knows no TV
    cast.context.connected_screens = ConnectedScreens::default();
    let mut after = cast.open(&ticket).await.unwrap();

    assert_eq!(next_state(&mut after).await, state);
}

#[database_test]
async fn keeps_the_new_connection_of_a_tv_when_its_old_one_ends_late(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let cast = Cast::new(&db).await;
    let ticket = cast.prepare(cast.snapshot()).await.unwrap();
    let mut old = cast.open(&ticket).await.unwrap();
    next_state(&mut old).await;

    let mut new = cast.open(&ticket).await.unwrap();
    let told_to_the_old = old.next_signal().await;
    drop(old);

    assert_eq!(told_to_the_old, None);
    let state = next_state(&mut new).await;
    assert_eq!(cast.shown_on_remote().await, Some(state));
}

#[database_test]
async fn plays_in_the_player_while_the_tv_is_away(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let cast = Cast::new(&db).await;
    let ticket = cast.prepare(cast.snapshot()).await.unwrap();
    let tv = cast.open(&ticket).await.unwrap();
    let tv_screen_id = current_screen(&cast.context, &cast.user).await.unwrap();

    let while_connected = cast.play_on(LAPTOP).await;
    drop(tv);
    let while_away = cast.play_on(LAPTOP).await;
    let back = cast.open(&ticket).await;

    assert_eq!(while_connected.screen_id, tv_screen_id);
    assert_eq!(while_away.screen_id, screen(LAPTOP));
    assert!(matches!(back, Err(OpenTvError::Refused)), "{back:?}");
}
