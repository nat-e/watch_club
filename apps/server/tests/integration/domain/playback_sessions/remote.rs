//! What a TV plays once it's connected: what the Remote and Play have it do, and what follows its
//! reports. Every video plays for 2 hours.

use std::{collections::BTreeSet, time::Duration};

use futures_util::{FutureExt as _, StreamExt as _};
use sqlx::PgPool;
use tokio::time;
use watch_club::{
    AppContext,
    changes::Change,
    db::Pool,
    domain::{
        accounts::{
            preferences::{self, AudioLanguage, Locale, UserPreferences},
            sessions::{self, SessionToken},
            users::{self, CurrentUser, UserId},
        },
        contents::{ContentId, ContentType, MediaId, MediaType},
        library::{media_files::MediaFileId, tracks::TrackId},
        playback::{self, MarkerKind, StartFrom},
        playback_sessions::{
            self, ControlScreenError, PlayedOn, PlayerSnapshot, RemoteCommand, ScreenPlayback,
            TvConnection, TvReport, TvSignal,
        },
        watch_progress,
    },
};
use watch_club_test_macros::database_test;

use super::{
    add_text_track, create_movie, current_screen, next_playback, next_state, resume_second, screen,
    track_names,
};
use crate::support::{self, LAPTOP, PASSWORD, PHONE};

/// A User whose TV plays the first Episode of a TV Show.
struct OnTv {
    context: AppContext,
    user: CurrentUser,
    session: SessionToken,
    tv_show: ContentId,
    /// Released, each in a video of its own but the last one, which is missing
    episodes: Vec<MediaId>,
    media_files: Vec<MediaFileId>,
    tv: TvConnection,
}

impl OnTv {
    /// Casts the first of 4 Episodes, of which the last is missing. The second one has no 720p
    /// Quality, and its languages come in another order.
    async fn new(db: &Pool) -> Self {
        let context = support::app_context(db).await;
        support::create_user(db, "ada").await;
        let (user, session) = sessions::sign_in(&context, "ada", PASSWORD.into())
            .await
            .unwrap();
        let tv_show =
            support::create_content(db, ContentType::TvShow, "9000002", "Example Show", None).await;
        let episodes = support::add_released_season(db, tv_show, 4).await;
        let source_id = support::create_filesystem_source(db, MediaType::TvShowEpisode).await;
        let mut media_files = Vec::new();
        for (index, (height, languages)) in [
            (1080, ["en", "fr"]),
            (480, ["fr", "en"]),
            (1080, ["en", "fr"]),
        ]
        .into_iter()
        .enumerate()
        {
            let path = format!("Example Show S01E0{}.mkv", index + 1);
            let media_file_id = support::create_media_file(db, source_id, &path).await;
            support::hold_part(db, media_file_id, episodes[index], 1).await;
            support::create_tracks(db, media_file_id, height, &languages, &languages).await;
            media_files.push(media_file_id);
        }

        playback_sessions::play(
            &context,
            &user,
            screen(PHONE),
            media_files[0],
            StartFrom::LastPosition,
        )
        .await
        .unwrap();
        let shown = PlayerSnapshot {
            media_file_id: media_files[0],
            position: Duration::ZERO,
            is_paused: false,
            tracks: None,
            quality: None,
        };
        let ticket = playback_sessions::prepare_cast(
            &context,
            &user,
            session.id(),
            screen(PHONE),
            "Living Room".to_owned(),
            shown,
        )
        .await
        .unwrap();
        let mut tv = TvConnection::open(context.clone(), ticket).await.unwrap();
        next_state(&mut tv).await;

        Self {
            context,
            user,
            session,
            tv_show,
            episodes,
            media_files,
            tv,
        }
    }

    async fn control(&self, command: RemoteCommand) -> Result<(), ControlScreenError> {
        playback_sessions::control_screen(&self.context, &self.user, command).await
    }

    /// Presses Play on the Media File, from the laptop.
    async fn play(&self, media_file_id: MediaFileId) -> PlayedOn {
        playback_sessions::play(
            &self.context,
            &self.user,
            screen(LAPTOP),
            media_file_id,
            StartFrom::LastPosition,
        )
        .await
        .unwrap()
    }

    async fn report_position(&self, media_file_id: MediaFileId, seconds: f64, is_paused: bool) {
        self.tv
            .handle_report(TvReport::Position {
                media_file_id,
                position_seconds: seconds,
                is_paused,
            })
            .await
            .unwrap();
    }

    async fn report_end(&self, media_file_id: MediaFileId) {
        self.tv
            .handle_report(TvReport::Ended { media_file_id })
            .await
            .unwrap();
    }

    /// Saves these preferences, which the User's next requests then have.
    async fn save_preferences(&mut self, preferences: UserPreferences) {
        self.user = preferences::save(&self.context, self.user.id, &preferences)
            .await
            .unwrap();
    }

    async fn set_prefers_sdh(&mut self, prefers_sdh: bool) {
        let preferences = UserPreferences {
            prefers_sdh,
            ..self.user.preferences.clone()
        };
        self.save_preferences(preferences).await;
    }

    async fn saved_text_track(&self) -> Option<TrackId> {
        sqlx::query_scalar!(
            r#"
            SELECT text_track_id
            FROM playback_sessions
            WHERE user_id = $1
            "#,
            self.user.id as UserId,
        )
        .fetch_one(&self.context.db)
        .await
        .unwrap()
    }

    /// Returns what the Remote shows, or None when the User isn't on a TV.
    async fn shown_on_remote(&self) -> Option<ScreenPlayback> {
        playback_sessions::get_playback_session(&self.context, &self.user)
            .await
            .unwrap()
            .and_then(|session| session.tv)
    }

    /// Has the User stop 30 minutes into the Media File, as if they had watched it before.
    async fn stop_halfway(&self, media_file_id: MediaFileId) {
        let position = Duration::from_mins(30);
        playback::record_position(&self.context, self.user.id, media_file_id, position)
            .await
            .unwrap();
    }

    /// Checks that the TV starts this Episode over, and that the User's progress in it, from
    /// `stop_halfway`, stays until the TV plays it.
    async fn assert_starts_over(&mut self, index: usize) {
        let (episode, media_file) = (self.episodes[index], self.media_files[index]);

        let state = next_state(&mut self.tv).await;
        assert_eq!(state.media_file_id, media_file);
        // It counts the time since the server started it
        assert!(state.position_seconds < 60.0, "{state:?}");

        // The TV reports where it starts before it plays
        self.report_position(media_file, 0.0, false).await;
        let db = self.context.db.clone();
        assert_eq!(resume_second(&db, &self.user, episode).await, Some(1800));
        self.report_position(media_file, 10.0, false).await;
        assert_eq!(resume_second(&db, &self.user, episode).await, Some(10));
    }

    async fn is_watched(&self, media_id: MediaId) -> bool {
        watch_progress::progress_by_media(&self.context.db, self.user.id, self.tv_show)
            .await
            .unwrap()
            .get(&media_id)
            .is_some_and(|progress| progress.is_watched)
    }
}

#[database_test]
async fn hands_play_pause_and_seek_to_the_tv_of_the_user_only(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut on_tv = OnTv::new(&db).await;
    let grace = support::create_user(&db, "grace").await;

    let by_grace =
        playback_sessions::control_screen(&on_tv.context, &grace, RemoteCommand::Pause).await;
    on_tv.control(RemoteCommand::Pause).await.unwrap();
    let position = Duration::from_millis(90_500);
    on_tv
        .control(RemoteCommand::Seek { position })
        .await
        .unwrap();
    on_tv.control(RemoteCommand::Play).await.unwrap();

    assert!(matches!(by_grace, Err(ControlScreenError::NoScreen)));
    let seen_by_grace = playback_sessions::get_playback_session(&on_tv.context, &grace).await;
    assert_eq!(seen_by_grace.unwrap(), None);
    for told in [TvSignal::Pause, TvSignal::Seek { position }, TvSignal::Play] {
        assert_eq!(on_tv.tv.next_signal().await, Some(told));
    }
}

#[database_test]
async fn shows_and_saves_what_the_tv_reports(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let on_tv = OnTv::new(&db).await;
    let (episode, media_file) = (on_tv.episodes[0], on_tv.media_files[0]);
    let mut changes = Box::pin(on_tv.context.changes.subscribe(&on_tv.user));

    for (seconds, is_paused, tells) in [
        (600.0, false, true),
        (610.0, false, true),
        (610.0, true, true),
        // Still paused at the same place
        (610.0, true, false),
    ] {
        on_tv.report_position(media_file, seconds, is_paused).await;

        let mut told = Vec::new();
        while let Some(change) = changes.next().now_or_never().flatten() {
            told.push(change);
        }
        assert_eq!(told.contains(&Change::PlaybackSession), tells, "{told:?}");
    }

    let shown = on_tv.shown_on_remote().await.unwrap();
    assert!(shown.is_paused);
    assert!((shown.position_seconds - 610.0).abs() < f64::EPSILON);
    assert_eq!(resume_second(&db, &on_tv.user, episode).await, Some(610));
}

#[database_test]
async fn makes_an_episode_watched_once_the_tv_reaches_its_credits(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let on_tv = OnTv::new(&db).await;
    let (episode, media_file) = (on_tv.episodes[0], on_tv.media_files[0]);
    // At 80% of its 2 hours
    support::create_markers(&db, media_file, &[(MarkerKind::Credits, 5760.0, 7200.0)]).await;

    on_tv.report_position(media_file, 5750.0, false).await;
    let just_before = on_tv.is_watched(episode).await;
    on_tv.report_position(media_file, 5760.0, false).await;

    assert!(!just_before);
    assert!(on_tv.is_watched(episode).await);
}

#[database_test]
async fn ignores_a_report_about_a_file_that_no_longer_plays(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut on_tv = OnTv::new(&db).await;
    let first_file = on_tv.media_files[0];
    on_tv.play(on_tv.media_files[1]).await;
    next_state(&mut on_tv.tv).await;

    on_tv.report_position(first_file, 600.0, false).await;
    on_tv.report_end(first_file).await;

    let shown = on_tv.shown_on_remote().await.unwrap();
    assert_eq!(shown.media[0].id, on_tv.episodes[1]);
    assert!(shown.position_seconds < 60.0);
    assert_eq!(
        resume_second(&db, &on_tv.user, on_tv.episodes[0]).await,
        None
    );
    assert!(!on_tv.is_watched(on_tv.episodes[0]).await);
}

#[database_test]
async fn plays_the_next_episode_and_stops_before_a_missing_one(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut on_tv = OnTv::new(&db).await;

    for index in [1, 2] {
        // Without any report before its end, as for a short video
        on_tv.report_end(on_tv.media_files[index - 1]).await;

        let state = next_state(&mut on_tv.tv).await;
        assert_eq!(state.media[0].id, on_tv.episodes[index]);
        assert_eq!(state.media_file_id, on_tv.media_files[index]);
        assert!(on_tv.is_watched(on_tv.episodes[index - 1]).await);
    }
    on_tv.report_end(on_tv.media_files[2]).await;

    assert_eq!(next_playback(&mut on_tv.tv).await, None);
    assert!(on_tv.is_watched(on_tv.episodes[2]).await);
    let session = playback_sessions::get_playback_session(&on_tv.context, &on_tv.user).await;
    assert_eq!(session.unwrap(), None);
}

#[database_test]
async fn starts_the_next_episode_over_though_its_user_stopped_in_it(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut on_tv = OnTv::new(&db).await;
    on_tv.stop_halfway(on_tv.media_files[1]).await;

    on_tv.report_end(on_tv.media_files[0]).await;

    on_tv.assert_starts_over(1).await;
}

#[database_test]
async fn starts_an_item_of_up_next_over_though_its_user_stopped_in_it(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut on_tv = OnTv::new(&db).await;
    let picked = on_tv.media_files[2];
    on_tv.stop_halfway(picked).await;

    on_tv
        .control(RemoteCommand::PlayMediaFile {
            media_file_id: picked,
        })
        .await
        .unwrap();

    on_tv.assert_starts_over(2).await;
}

#[database_test]
async fn plays_on_the_tv_while_the_user_is_on_it(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut on_tv = OnTv::new(&db).await;
    let third = on_tv.media_files[2];
    on_tv.stop_halfway(third).await;
    let mut changes = Box::pin(on_tv.context.changes.subscribe(&on_tv.user));

    let tv_screen_id = current_screen(&on_tv.context, &on_tv.user).await.unwrap();
    let again = on_tv.play(on_tv.media_files[0]).await;

    assert_eq!(again.screen_id, tv_screen_id);
    assert_eq!(changes.next().now_or_never(), None);
    assert_eq!(on_tv.tv.next_signal().now_or_never(), None);

    let another = on_tv.play(on_tv.media_files[2]).await;

    assert_eq!(another.screen_id, tv_screen_id);
    assert_eq!(another.playback.playing.media_file_id, third);
    assert_eq!(
        changes.next().now_or_never(),
        Some(Some(Change::PlaybackSession))
    );
    let state = next_state(&mut on_tv.tv).await;
    assert_eq!(state.media_file_id, third);
    assert!((state.position_seconds - 1800.0).abs() < 60.0);
}

#[database_test]
async fn keeps_the_languages_in_a_tv_show_but_not_in_another_content(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut on_tv = OnTv::new(&db).await;
    let (_, movie_file) = create_movie(&db).await;
    support::create_tracks(&db, movie_file, 1080, &["en", "fr"], &["en", "fr"]).await;
    let shown = on_tv.shown_on_remote().await.unwrap();
    assert_eq!(track_names(&shown), (Some("English"), None));

    for command in [
        RemoteCommand::PickAudio {
            track_id: shown.audio_tracks[1].id,
        },
        RemoteCommand::PickSubtitles {
            track_id: Some(shown.text_tracks[0].id),
        },
    ] {
        on_tv.control(command).await.unwrap();
        next_state(&mut on_tv.tv).await;
    }
    on_tv.report_end(on_tv.media_files[0]).await;
    let second = next_state(&mut on_tv.tv).await;
    on_tv
        .control(RemoteCommand::PickSubtitles { track_id: None })
        .await
        .unwrap();
    next_state(&mut on_tv.tv).await;
    on_tv.play(on_tv.media_files[2]).await;
    let third = next_state(&mut on_tv.tv).await;
    on_tv.play(movie_file).await;
    let another_content = next_state(&mut on_tv.tv).await;

    assert_eq!(track_names(&second), (Some("French"), Some("English")));
    assert_eq!(track_names(&third), (Some("French"), None));
    assert_eq!(track_names(&another_content), (Some("English"), None));
}

#[database_test]
async fn follows_prefer_sdh_as_soon_as_it_changes(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut on_tv = OnTv::new(&db).await;
    add_text_track(&db, on_tv.media_files[0], "subrip", "en", true).await;
    let english = on_tv.shown_on_remote().await.unwrap().text_tracks[0].id;
    let mut changes = Box::pin(on_tv.context.changes.subscribe(&on_tv.user));

    for (picked, while_on, while_off) in [
        (Some(english), Some("English (SDH)"), Some("English")),
        (None, None, None),
    ] {
        on_tv
            .control(RemoteCommand::PickSubtitles { track_id: picked })
            .await
            .unwrap();
        next_state(&mut on_tv.tv).await;
        while changes.next().now_or_never().is_some() {}

        for (prefers_sdh, subtitles) in [(true, while_on), (false, while_off)] {
            on_tv.set_prefers_sdh(prefers_sdh).await;

            assert_eq!(
                changes.next().now_or_never(),
                Some(Some(Change::PlaybackSession))
            );
            let state = next_state(&mut on_tv.tv).await;
            assert_eq!(track_names(&state), (Some("English"), subtitles));
            let shown = on_tv.shown_on_remote().await.unwrap();
            assert_eq!(shown.text_tracks, state.text_tracks);
            assert_eq!(shown.text_track_id, state.text_track_id);
        }
    }
}

#[database_test]
async fn follows_the_locale_but_not_the_languages_that_videos_start_with(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut on_tv = OnTv::new(&db).await;
    let mut changes = Box::pin(on_tv.context.changes.subscribe(&on_tv.user));

    let other_languages = UserPreferences {
        audio_language: AudioLanguage::Fr,
        subtitle_language: None,
        languages_without_subtitles: BTreeSet::new(),
        ..on_tv.user.preferences.clone()
    };
    on_tv.save_preferences(other_languages.clone()).await;

    assert_eq!(on_tv.tv.next_signal().now_or_never(), None);
    assert_eq!(changes.next().now_or_never(), None);

    let in_french = UserPreferences {
        locale: Locale::FrFr,
        ..other_languages
    };
    on_tv.save_preferences(in_french).await;

    assert_eq!(on_tv.tv.next_signal().await, Some(TvSignal::SessionChanged));
    let state = on_tv.tv.read_playback().await.unwrap().unwrap();
    assert_eq!(track_names(&state.playback), (Some("Anglais"), None));
    assert_eq!(state.locale, Locale::FrFr);
}

#[database_test]
async fn picks_the_choice_in_place_of_a_text_track_it_replaced(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut on_tv = OnTv::new(&db).await;
    let media_file_id = on_tv.media_files[0];
    let sdh = add_text_track(&db, media_file_id, "subrip", "en", true).await;
    let pictures = add_text_track(&db, media_file_id, "hdmv_pgs_subtitle", "en", false).await;
    let spanish = add_text_track(&db, media_file_id, "subrip", "es", false).await;
    let regular = on_tv.shown_on_remote().await.unwrap().text_tracks[0].id;
    on_tv.set_prefers_sdh(true).await;

    // From a Remote that still shows the old choices
    on_tv
        .control(RemoteCommand::PickSubtitles {
            track_id: Some(regular),
        })
        .await
        .unwrap();
    assert_eq!(on_tv.saved_text_track().await, Some(sdh));

    for no_choice in [pictures, spanish] {
        let refused = on_tv
            .control(RemoteCommand::PickSubtitles {
                track_id: Some(no_choice),
            })
            .await;
        assert!(
            matches!(refused, Err(ControlScreenError::NotAvailable)),
            "{refused:?}"
        );
    }
    assert_eq!(on_tv.saved_text_track().await, Some(sdh));
}

#[database_test]
async fn turns_subtitles_off_when_an_older_app_picks_the_forced_ones(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut on_tv = OnTv::new(&db).await;
    let forced = add_text_track(&db, on_tv.media_files[0], "subrip", "en", false).await;
    support::mark_as_forced(&db, &forced.to_string()).await;
    let shown = on_tv.shown_on_remote().await.unwrap();
    assert!(shown.text_tracks.iter().all(|track| track.id != forced));

    for picked in [shown.text_tracks[0].id, forced] {
        on_tv
            .control(RemoteCommand::PickSubtitles {
                track_id: Some(picked),
            })
            .await
            .unwrap();
        next_state(&mut on_tv.tv).await;
    }

    assert_eq!(on_tv.saved_text_track().await, None);
}

#[database_test]
async fn keeps_the_quality_for_the_files_that_have_it(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut on_tv = OnTv::new(&db).await;

    on_tv
        .control(RemoteCommand::PickQuality {
            quality: Some("720p".to_owned()),
        })
        .await
        .unwrap();

    let mut qualities = vec![next_state(&mut on_tv.tv).await.quality];
    for index in [1, 2] {
        on_tv.play(on_tv.media_files[index]).await;
        qualities.push(next_state(&mut on_tv.tv).await.quality);
    }
    let picked = Some("720p".to_owned());
    assert_eq!(qualities, [picked.clone(), None, picked]);
}

#[database_test]
async fn refuses_what_the_file_playing_doesnt_have(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let on_tv = OnTv::new(&db).await;
    let shown = on_tv.shown_on_remote().await.unwrap();
    // A Text Track is no Audio Track, and the other way round
    let audio_track = shown.audio_tracks[0].id;
    let text_track = shown.text_tracks[0].id;
    let source_id = support::create_filesystem_source(&db, MediaType::TvShowEpisode).await;
    let unmatched = support::create_media_file(&db, source_id, "Unknown.mkv").await;

    for command in [
        RemoteCommand::PickAudio {
            track_id: text_track,
        },
        RemoteCommand::PickSubtitles {
            track_id: Some(audio_track),
        },
        RemoteCommand::PickQuality {
            quality: Some("360p".to_owned()),
        },
        RemoteCommand::PlayMediaFile {
            media_file_id: unmatched,
        },
    ] {
        let refused = on_tv.control(command).await;
        assert!(
            matches!(refused, Err(ControlScreenError::NotAvailable)),
            "{refused:?}"
        );
    }
    assert_eq!(
        on_tv.shown_on_remote().await.unwrap().screen_name,
        "Living Room"
    );
}

#[database_test]
async fn plays_an_item_of_up_next(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut on_tv = OnTv::new(&db).await;

    let up_next = playback_sessions::list_up_next(&on_tv.context, &on_tv.user)
        .await
        .unwrap();
    let picked = &up_next[1];
    on_tv
        .control(RemoteCommand::PlayMediaFile {
            media_file_id: picked.media_file_id,
        })
        .await
        .unwrap();

    // Up to the missing one
    let files: Vec<_> = up_next.iter().map(|item| item.media_file_id).collect();
    assert_eq!(files, on_tv.media_files[1..]);
    let state = next_state(&mut on_tv.tv).await;
    assert_eq!(state.media_file_id, on_tv.media_files[2]);
}

#[database_test]
async fn ends_on_stop_casting_for_good(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut on_tv = OnTv::new(&db).await;

    on_tv.control(RemoteCommand::StopCasting).await.unwrap();

    assert_eq!(next_playback(&mut on_tv.tv).await, None);
    // A report on its way doesn't bring it back
    on_tv
        .report_position(on_tv.media_files[0], 600.0, false)
        .await;
    assert_eq!(on_tv.shown_on_remote().await, None);
    let again = on_tv.control(RemoteCommand::StopCasting).await;
    assert!(
        matches!(again, Err(ControlScreenError::NoScreen)),
        "{again:?}"
    );
}

#[database_test]
async fn stops_at_the_next_report_once_the_device_that_cast_signs_out(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut on_tv = OnTv::new(&db).await;

    sessions::sign_out(&on_tv.context, &on_tv.session)
        .await
        .unwrap();
    on_tv
        .report_position(on_tv.media_files[0], 600.0, false)
        .await;

    assert_eq!(next_playback(&mut on_tv.tv).await, None);
    assert_eq!(on_tv.shown_on_remote().await, None);
    assert_eq!(
        resume_second(&db, &on_tv.user, on_tv.episodes[0]).await,
        None
    );
}

#[database_test]
async fn stops_at_the_next_report_once_its_user_is_deleted(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut on_tv = OnTv::new(&db).await;

    // Which deletes their Playback Session too
    users::delete(&on_tv.context, on_tv.user.id).await.unwrap();
    on_tv
        .report_position(on_tv.media_files[0], 600.0, false)
        .await;

    let told = time::timeout(Duration::from_secs(10), next_playback(&mut on_tv.tv))
        .await
        .expect("the TV is told nothing");
    assert_eq!(told, None);
}

#[database_test]
async fn is_watching_now_while_the_tv_plays_on(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let on_tv = OnTv::new(&db).await;
    let grace = support::create_user(&db, "grace").await;
    let first = on_tv.media_files[0];
    let context = on_tv.context.clone();
    let seen_count = async || {
        playback_sessions::list_watching_now(&context, &grace)
            .await
            .unwrap()
            .len()
    };

    let once_connected = seen_count().await;
    // It seeks while it's paused, then says so again
    on_tv.report_position(first, 60.0, true).await;
    on_tv.report_position(first, 60.0, true).await;
    let while_paused = seen_count().await;
    on_tv.report_position(first, 70.0, false).await;

    assert_eq!(once_connected, 0);
    assert_eq!(while_paused, 0);
    assert_eq!(seen_count().await, 1);
}

#[database_test]
async fn isnt_watching_now_when_the_tv_only_says_a_video_ended(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let on_tv = OnTv::new(&db).await;
    let grace = support::create_user(&db, "grace").await;

    on_tv.report_end(on_tv.media_files[0]).await;

    let seen = playback_sessions::list_watching_now(&on_tv.context, &grace)
        .await
        .unwrap();
    assert_eq!(seen, []);
}
