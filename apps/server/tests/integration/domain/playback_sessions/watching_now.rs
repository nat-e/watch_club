//! Watching Now: who every User sees, and when.

use std::iter;

use futures_util::{FutureExt as _, StreamExt as _};
use sqlx::PgPool;
use watch_club::{
    AppContext,
    changes::Change,
    db::Pool,
    domain::{
        accounts::users::{self, CurrentUser},
        contents::{ContentType, MediaNumbers, MediaType},
        library::media_files::MediaFileId,
        playback_sessions::{self, ScreenCommand, ScreenReport, UserWatchingNow},
    },
};
use watch_club_test_macros::database_test;

use crate::support;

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
async fn shows_a_user_as_they_play(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let episodes = create_episodes(&db).await;
    let mut graces_changes = Box::pin(context.changes.subscribe(&grace));
    let mut told_grace = || graces_changes.next().now_or_never().flatten();
    let watching_now = Some(Change::WatchingNow);

    let screen = support::watch(&context, &ada, episodes[0]).await;
    assert_eq!(told_grace(), watching_now);
    assert_eq!(names_seen_by(&context, &grace).await, ["ada"]);
    assert_eq!(names_seen_by(&context, &ada).await, ["ada"]);

    // They seek, then pause, then play on
    let mut shown = support::shown(episodes[0], 600);
    for (is_paused, tells, seen) in [
        (false, None, vec!["ada"]),
        (true, watching_now, vec![]),
        (true, None, vec![]),
        (false, watching_now, vec!["ada"]),
    ] {
        shown.snapshot.is_paused = is_paused;
        let report = ScreenReport::Shown(shown.clone());
        screen.handle_report(report).await.unwrap();
        assert_eq!(told_grace(), tells);
        assert_eq!(names_seen_by(&context, &grace).await, seen);
        assert_eq!(names_seen_by(&context, &ada).await, seen);
    }

    drop(screen);
    assert_eq!(told_grace(), watching_now);
    assert_eq!(names_seen_by(&context, &grace).await, Vec::<String>::new());
    assert_eq!(names_seen_by(&context, &ada).await, Vec::<String>::new());
}

#[database_test]
async fn removes_a_user_as_they_stop_their_screen(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let episodes = create_episodes(&db).await;
    let _screen = support::watch(&context, &ada, episodes[0]).await;

    playback_sessions::control_screen(&context, &ada, ScreenCommand::Stop).unwrap();

    assert_eq!(seen_by(&context, &grace).await, []);
    assert_eq!(seen_by(&context, &ada).await, []);
}

#[database_test]
async fn tells_a_user_that_they_start_and_leave(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let episodes = create_episodes(&db).await;
    let mut changes = Box::pin(context.changes.subscribe(&ada));
    // Her apps also hear of her Playback Session
    let mut told_ada =
        || -> Vec<Change> { iter::from_fn(|| changes.next().now_or_never().flatten()).collect() };

    let screen = support::watch(&context, &ada, episodes[0]).await;
    assert!(told_ada().contains(&Change::WatchingNow));

    drop(screen);
    assert!(told_ada().contains(&Change::WatchingNow));
}

#[database_test]
async fn puts_the_last_to_start_a_media_file_first(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let remy = support::create_user(&db, "remy").await;
    let episodes = create_episodes(&db).await;

    let adas_screen = support::watch(&context, &ada, episodes[0]).await;
    let _graces_screen = support::watch(&context, &grace, episodes[0]).await;
    let once_started = names_seen_by(&context, &remy).await;
    let next = ScreenReport::Shown(support::shown(episodes[1], 0));
    adas_screen.handle_report(next).await.unwrap();
    let once_moved_on = seen_by(&context, &remy).await;

    assert_eq!(once_started, ["grace", "ada"]);
    assert_eq!(once_moved_on[0].user.username, "ada");
    assert_eq!(once_moved_on[0].media[0].number_in_group, Some(2));
    assert_eq!(once_moved_on[1].user.username, "grace");
    assert_eq!(once_moved_on[1].media[0].number_in_group, Some(1));
}

#[database_test]
async fn puts_the_user_who_asks_before_the_others(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let remy = support::create_user(&db, "remy").await;
    let episodes = create_episodes(&db).await;

    let _adas_screen = support::watch(&context, &ada, episodes[0]).await;
    let _graces_screen = support::watch(&context, &grace, episodes[0]).await;
    let _remys_screen = support::watch(&context, &remy, episodes[0]).await;

    let seen_by_ada = names_seen_by(&context, &ada).await;
    let seen_by_grace = names_seen_by(&context, &grace).await;
    assert_eq!(seen_by_ada, ["ada", "remy", "grace"]);
    assert_eq!(seen_by_grace, ["grace", "remy", "ada"]);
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

    let _screen = support::watch(&context, &ada, media_file_id).await;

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
    let _adas_screen = support::watch(&context, &ada, episodes[0]).await;
    let _graces_screen = support::watch(&context, &grace, episodes[1]).await;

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
