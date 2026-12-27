//! Watching Now in Players: who the others see, and when they leave. `remote` has the TVs'.

use std::time::Duration;

use futures_util::{FutureExt as _, StreamExt as _};
use sqlx::PgPool;
use tokio::{task, time};
use watch_club::{
    AppContext,
    changes::Change,
    db::Pool,
    domain::{
        accounts::users::{self, CurrentUser},
        contents::{ContentType, MediaNumbers, MediaType},
        library::media_files::MediaFileId,
        playback::StartFrom,
        playback_sessions::{self, PlayerReportError, UserWatchingNow},
    },
};
use watch_club_test_macros::database_test;

use super::{create_movie, screen};
use crate::support::{self, LAPTOP, PHONE};

async fn play(context: &AppContext, user: &CurrentUser, media_file_id: MediaFileId) {
    playback_sessions::play(
        context,
        user,
        screen(PHONE),
        media_file_id,
        StartFrom::LastPosition,
        None,
    )
    .await
    .unwrap();
}

/// Saves a position from the User's phone.
async fn report(
    context: &AppContext,
    user: &CurrentUser,
    media_file_id: MediaFileId,
    second: u64,
) -> Result<(), PlayerReportError> {
    let position = Duration::from_secs(second);
    playback_sessions::record_position(context, user.id, screen(PHONE), media_file_id, position)
        .await
}

/// Plays the Media File on the User's phone, which saves a first position.
async fn watch(context: &AppContext, user: &CurrentUser, media_file_id: MediaFileId) {
    play(context, user, media_file_id).await;
    report(context, user, media_file_id, 10).await.unwrap();
}

async fn seen_by(context: &AppContext, user: &CurrentUser) -> Vec<UserWatchingNow> {
    playback_sessions::list_watching_now(context, user)
        .await
        .unwrap()
}

/// Returns the names of the Users that this one sees, in order.
async fn names_seen_by(context: &AppContext, user: &CurrentUser) -> Vec<String> {
    let users = seen_by(context, user).await;
    users.into_iter().map(|it| it.user.username).collect()
}

/// Skips this long, and lets the tasks that waited for it run. The clock only stops meanwhile, as the
/// database's timeouts would otherwise run out at once.
async fn skip(duration: Duration) {
    time::pause();
    time::sleep(duration).await;
    task::yield_now().await;
    time::resume();
}

/// Saves two Episodes, each in a video of its own, and returns the videos.
async fn create_episodes(db: &Pool) -> Vec<MediaFileId> {
    let tv_show =
        support::create_content(db, ContentType::TvShow, "9000002", "Example Show", None).await;
    let mut media_files = Vec::new();
    for episode in support::add_released_season(db, tv_show, 2).await {
        support::add_media_to_library(db, episode).await;
        media_files.push(support::media_file_of(db, episode).await);
    }
    media_files
}

#[database_test]
async fn shows_a_user_to_the_others_once_their_player_saves_a_position(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let (_, movie) = create_movie(&db).await;
    let mut graces_changes = Box::pin(context.changes.subscribe(&grace));

    play(&context, &ada, movie).await;
    let once_playing = seen_by(&context, &grace).await;
    let told_once_playing = graces_changes.next().now_or_never();
    report(&context, &ada, movie, 10).await.unwrap();

    assert_eq!(once_playing, []);
    assert_eq!(told_once_playing, None);
    assert_eq!(names_seen_by(&context, &grace).await, ["ada"]);
    assert_eq!(names_seen_by(&context, &ada).await, Vec::<String>::new());
    assert_eq!(
        graces_changes.next().now_or_never(),
        Some(Some(Change::WatchingNow))
    );
}

#[database_test]
async fn puts_the_last_to_start_a_media_file_first(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let remy = support::create_user(&db, "remy").await;
    let episodes = create_episodes(&db).await;

    watch(&context, &ada, episodes[0]).await;
    watch(&context, &grace, episodes[0]).await;
    report(&context, &ada, episodes[0], 20).await.unwrap();
    let once_started = names_seen_by(&context, &remy).await;
    let mut changes = Box::pin(context.changes.subscribe(&remy));
    report(&context, &ada, episodes[0], 30).await.unwrap();
    let told_in_the_same_file = changes.next().now_or_never();
    report(&context, &ada, episodes[1], 10).await.unwrap();
    let told_in_the_next_file = changes.next().now_or_never();
    let once_moved_on = seen_by(&context, &remy).await;

    assert_eq!(once_started, ["grace", "ada"]);
    assert_eq!(told_in_the_same_file, None);
    assert_eq!(told_in_the_next_file, Some(Some(Change::WatchingNow)));
    assert_eq!(once_moved_on[0].user.username, "ada");
    assert_eq!(once_moved_on[0].media[0].number_in_group, Some(2));
    assert_eq!(once_moved_on[1].user.username, "grace");
    assert_eq!(once_moved_on[1].media[0].number_in_group, Some(1));
}

#[database_test]
async fn leaves_a_minute_after_the_last_position(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let (_, movie) = create_movie(&db).await;
    watch(&context, &ada, movie).await;
    let mut changes = Box::pin(context.changes.subscribe(&grace));

    skip(Duration::from_secs(40)).await;
    report(&context, &ada, movie, 20).await.unwrap();
    skip(Duration::from_secs(40)).await;
    let while_watching = names_seen_by(&context, &grace).await;
    let told_while_watching = changes.next().now_or_never();
    skip(Duration::from_secs(20)).await;
    let told_once_gone = changes.next().await;

    assert_eq!(while_watching, ["ada"]);
    assert_eq!(told_while_watching, None);
    assert_eq!(told_once_gone, Some(Change::WatchingNow));
    assert_eq!(names_seen_by(&context, &grace).await, Vec::<String>::new());
    assert_eq!(changes.next().now_or_never(), None);

    // They can come back, and leave again
    report(&context, &ada, movie, 30).await.unwrap();
    assert_eq!(changes.next().await, Some(Change::WatchingNow));
    assert_eq!(names_seen_by(&context, &grace).await, ["ada"]);
    skip(Duration::from_mins(1)).await;
    assert_eq!(changes.next().await, Some(Change::WatchingNow));
    assert_eq!(names_seen_by(&context, &grace).await, Vec::<String>::new());
}

#[database_test]
async fn leaves_out_a_position_refused_as_the_user_plays_elsewhere(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let (_, movie) = create_movie(&db).await;

    play(&context, &ada, movie).await;
    playback_sessions::play(
        &context,
        &ada,
        screen(LAPTOP),
        movie,
        StartFrom::LastPosition,
        None,
    )
    .await
    .unwrap();
    let refused = report(&context, &ada, movie, 10).await;

    assert!(
        matches!(refused, Err(PlayerReportError::PlayingElsewhere)),
        "{refused:?}"
    );
    assert_eq!(seen_by(&context, &grace).await, []);
}

#[database_test]
async fn shows_both_episodes_of_a_file_in_watching_order(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let tv_show =
        support::create_content(&db, ContentType::TvShow, "9000002", "Example Show", None).await;
    // The second one was saved first
    let episodes = support::add_episodes(&db, tv_show, &[(1, 2, "Two"), (1, 1, "One")]).await;
    let source_id = support::create_filesystem_source(&db, MediaType::TvShowEpisode).await;
    let media_file_id = support::create_media_file(&db, source_id, "Example S01E01E02.mkv").await;
    support::hold_part(&db, media_file_id, episodes[0], 1).await;
    // Both Parts of an Episode count once
    support::hold_part(&db, media_file_id, episodes[1], 1).await;
    support::hold_part(&db, media_file_id, episodes[1], 2).await;

    watch(&context, &ada, media_file_id).await;

    let seen = seen_by(&context, &grace).await;
    let numbers = [1, 2].map(|number| MediaNumbers {
        group_number: Some(1),
        number_in_group: Some(number),
    });
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].media, numbers);
}

#[database_test]
async fn leaves_out_a_deleted_user_and_a_deleted_media_file(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let remy = support::create_user(&db, "remy").await;
    let episodes = create_episodes(&db).await;
    watch(&context, &ada, episodes[0]).await;
    watch(&context, &grace, episodes[1]).await;

    users::delete(&context, ada.id).await.unwrap();
    let without_ada = names_seen_by(&context, &remy).await;
    sqlx::query!(
        "DELETE FROM media_files WHERE id = $1",
        episodes[1] as MediaFileId
    )
    .execute(&db)
    .await
    .unwrap();

    assert_eq!(without_ada, ["grace"]);
    assert_eq!(names_seen_by(&context, &remy).await, Vec::<String>::new());
}
