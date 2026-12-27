//! Playback Sessions, through `domain::playback_sessions`: the one Screen a User's plays on, and the
//! positions it refuses from the others.

mod casting;
mod player_connection;
mod remote;
mod watching_now;

use std::time::Duration;

use futures_util::{FutureExt as _, StreamExt as _};
use sqlx::PgPool;
use watch_club::{
    AppContext,
    changes::Change,
    db::Pool,
    domain::{
        accounts::users::CurrentUser,
        contents::{ContentType, MediaId, MediaType},
        library::{media_files::MediaFileId, tracks::TrackId},
        playback::{GetPlaybackError, StartFrom},
        playback_sessions::{
            self, PlayerReportError, ScreenId, ScreenPlayback, TvConnection, TvSignal,
        },
        watch_progress,
    },
};
use watch_club_test_macros::database_test;

use crate::support;

/// Returns the ID of a Player.
fn screen(id: &str) -> ScreenId {
    serde_json::from_value(id.into()).unwrap()
}

/// Saves a Movie with one video of 2 hours, and returns its Media and its video.
async fn create_movie(db: &Pool) -> (MediaId, MediaFileId) {
    let movie = support::create_content(db, ContentType::Movie, "9000001", "Example", None).await;
    let media_id = support::media_ids(db, movie).await[0];
    let source_id = support::create_filesystem_source(db, MediaType::Movie).await;
    let media_file_id = support::create_media_file(db, source_id, "Example.mkv").await;
    support::hold_part(db, media_file_id, media_id, 1).await;
    (media_id, media_file_id)
}

/// Adds a Text Track to the Media File, after those that `create_tracks` gave it, and returns its ID.
async fn add_text_track(
    db: &Pool,
    media_file_id: MediaFileId,
    codec: &str,
    language: &str,
    is_sdh: bool,
) -> TrackId {
    sqlx::query_scalar!(
        r#"
        INSERT INTO text_tracks (
            media_file_id, stream_index, codec, language, is_default, is_forced, is_sdh
        )
        SELECT $1, max(stream_index) + 1, $2, $3, false, false, $4
        FROM text_tracks
        WHERE media_file_id = $1
        RETURNING id
        "#,
        media_file_id as MediaFileId,
        codec,
        language,
        is_sdh,
    )
    .fetch_one(db)
    .await
    .unwrap()
}

/// Returns the names of the audio and the subtitles that play.
fn track_names(playback: &ScreenPlayback) -> (Option<&str>, Option<&str>) {
    let audio = playback
        .audio_tracks
        .iter()
        .find(|track| Some(track.id) == playback.audio_track_id);
    let text = playback
        .text_tracks
        .iter()
        .find(|track| Some(track.id) == playback.text_track_id);
    (
        audio.map(|track| track.name.as_str()),
        text.map(|track| track.name.as_str()),
    )
}

/// Returns the Screen that the User's Playback Session plays on, or None without a session.
async fn current_screen(context: &AppContext, user: &CurrentUser) -> Option<ScreenId> {
    playback_sessions::get_playback_session(context, user)
        .await
        .unwrap()
        .map(|session| session.screen_id)
}

/// Waits for the session to change, and returns what the TV then plays, or None when it stops.
async fn next_playback(tv: &mut TvConnection) -> Option<ScreenPlayback> {
    assert_eq!(tv.next_signal().await, Some(TvSignal::SessionChanged));
    let state = tv.read_playback().await.unwrap();
    state.map(|state| state.playback)
}

/// Waits for the session to change, and returns what the TV then plays.
async fn next_state(tv: &mut TvConnection) -> ScreenPlayback {
    next_playback(tv).await.expect("the TV has to stop")
}

/// Returns the second the User resumes the Media from.
async fn resume_second(db: &Pool, user: &CurrentUser, media_id: MediaId) -> Option<u64> {
    let mut transaction = db.begin().await.unwrap();
    watch_progress::last_played(&mut transaction, user.id, &[media_id])
        .await
        .unwrap()
        .map(|last_played| last_played.resume_point.position.as_secs())
}

#[database_test]
async fn only_the_last_player_that_plays_saves_the_position(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (media_id, media_file_id) = create_movie(&db).await;
    let (phone, laptop) = (screen(support::PHONE), screen(support::LAPTOP));
    let report = async |screen_id, second| {
        let position = Duration::from_secs(second);
        playback_sessions::record_position(&context, ada.id, screen_id, media_file_id, position)
            .await
    };

    playback_sessions::play(
        &context,
        &ada,
        phone,
        media_file_id,
        StartFrom::LastPosition,
        None,
    )
    .await
    .unwrap();
    report(phone, 60).await.unwrap();
    let on_the_laptop = playback_sessions::play(
        &context,
        &ada,
        laptop,
        media_file_id,
        StartFrom::LastPosition,
        None,
    )
    .await
    .unwrap();
    let refused = report(phone, 90).await;

    // It starts where the phone stopped
    assert_eq!(on_the_laptop.screen_id, laptop);
    assert_eq!(on_the_laptop.playback.start, Duration::from_secs(60));
    assert!(
        matches!(refused, Err(PlayerReportError::PlayingElsewhere)),
        "{refused:?}"
    );
    assert_eq!(current_screen(&context, &ada).await, Some(laptop));
    assert_eq!(resume_second(&db, &ada, media_id).await, Some(60));

    report(laptop, 120).await.unwrap();
    assert_eq!(resume_second(&db, &ada, media_id).await, Some(120));
}

#[database_test]
async fn leaves_one_screen_when_two_players_play_at_once(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (_, media_file_id) = create_movie(&db).await;
    let (phone, laptop) = (screen(support::PHONE), screen(support::LAPTOP));

    let (on_phone, on_laptop) = tokio::join!(
        playback_sessions::play(
            &context,
            &ada,
            phone,
            media_file_id,
            StartFrom::LastPosition,
            None,
        ),
        playback_sessions::play(
            &context,
            &ada,
            laptop,
            media_file_id,
            StartFrom::LastPosition,
            None,
        ),
    );
    on_phone.unwrap();
    on_laptop.unwrap();

    let mut saved_count = 0;
    for screen_id in [phone, laptop] {
        let position = Duration::from_mins(1);
        let saved = playback_sessions::record_position(
            &context,
            ada.id,
            screen_id,
            media_file_id,
            position,
        )
        .await;
        saved_count += usize::from(saved.is_ok());
    }
    assert_eq!(saved_count, 1);
}

#[database_test]
async fn tells_only_the_users_apps_when_the_session_moves_to_another_screen(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let (_, media_file_id) = create_movie(&db).await;
    let mut adas_changes = Box::pin(context.changes.subscribe(&ada));
    let mut graces_changes = Box::pin(context.changes.subscribe(&grace));

    for (screen_id, tells) in [
        (support::PHONE, true),
        // Another Media File, or the same one again, in the same Player
        (support::PHONE, false),
        (support::LAPTOP, true),
    ] {
        playback_sessions::play(
            &context,
            &ada,
            screen(screen_id),
            media_file_id,
            StartFrom::LastPosition,
            None,
        )
        .await
        .unwrap();

        let told = adas_changes.next().now_or_never().flatten();
        assert_eq!(told, tells.then_some(Change::PlaybackSession));
    }
    assert_eq!(graces_changes.next().now_or_never(), None);
}

#[database_test]
async fn stays_on_its_screen_when_another_player_opens_what_it_cant_play(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (_, media_file_id) = create_movie(&db).await;
    let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
    let unmatched = support::create_media_file(&db, source_id, "Unknown.mkv").await;
    let (phone, laptop) = (screen(support::PHONE), screen(support::LAPTOP));

    playback_sessions::play(
        &context,
        &ada,
        phone,
        media_file_id,
        StartFrom::LastPosition,
        None,
    )
    .await
    .unwrap();
    let refused = playback_sessions::play(
        &context,
        &ada,
        laptop,
        unmatched,
        StartFrom::LastPosition,
        None,
    )
    .await;

    assert!(
        matches!(refused, Err(GetPlaybackError::NotInLibrary)),
        "{refused:?}"
    );
    assert_eq!(current_screen(&context, &ada).await, Some(phone));
}
