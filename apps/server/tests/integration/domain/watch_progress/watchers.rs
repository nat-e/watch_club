//! The Watchers of a Content, through `domain::watch_progress::list_watchers`.

use std::time::Duration;

use jiff::{Timestamp, ToSpan as _};
use sqlx::PgPool;
use watch_club::{
    db::Pool,
    domain::{
        accounts::users::{CurrentUser, UserId},
        contents::{ContentId, ContentType, MediaId, MediaType},
        playback,
        watch_progress::{self, WatchedScope, continue_watching},
    },
};
use watch_club_test_macros::database_test;

use super::{add_video, age_progress, create_movie, create_tv_show, days_from_today, mark, play};
use crate::support;

/// Returns the Content's Watchers, in order: their Username, and whether they finished it.
async fn list(db: &Pool, content_id: ContentId) -> Vec<(String, bool)> {
    let watchers = watch_progress::list_watchers(db, content_id).await.unwrap();
    watchers
        .into_iter()
        .map(|watcher| (watcher.user.username, watcher.is_watched))
        .collect()
}

/// Returns a Watcher as `list` does.
fn watcher(username: &str, is_watched: bool) -> (String, bool) {
    (username.to_owned(), is_watched)
}

/// Sets when the User last watched the Media.
async fn set_last_watched_at(
    db: &Pool,
    user: &CurrentUser,
    media_id: MediaId,
    last_watched_at: Timestamp,
) {
    sqlx::query!(
        "UPDATE watch_progress SET last_watched_at = $3 WHERE user_id = $1 AND media_id = $2",
        user.id as UserId,
        media_id as MediaId,
        jiff_sqlx::Timestamp::from(last_watched_at),
    )
    .execute(db)
    .await
    .unwrap();
}

#[database_test]
async fn are_those_who_finished_a_movie_or_are_10_percent_into_it(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let joan = support::create_user(&db, "joan").await;
    support::create_user(&db, "mary").await;
    let (movie, _, video) = create_movie(&db, "9000101").await;
    let (other_movie, _, other_video) = create_movie(&db, "9000102").await;
    let just_before = Duration::from_mins(12) - Duration::from_millis(1);

    playback::record_position(&context, joan.id, video, just_before)
        .await
        .unwrap();
    play(&context, &joan, other_video, 119).await;
    play(&context, &grace, video, 12).await;
    play(&context, &ada, video, 119).await;

    assert_eq!(
        list(&db, movie).await,
        [watcher("ada", true), watcher("grace", false)]
    );
    assert_eq!(list(&db, other_movie).await, [watcher("joan", true)]);
}

#[database_test]
async fn finished_a_tv_show_once_they_watched_every_released_episode(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let (tv_show, episodes) = create_tv_show(&db, 3).await;
    support::set_release_date(&db, episodes[2], &days_from_today(1)).await;
    let first_episode = WatchedScope::Media {
        media_id: episodes[0],
    };

    mark(&db, &ada, tv_show, first_episode, true).await;
    let with_one_episode = list(&db, tv_show).await;
    mark(&db, &ada, tv_show, WatchedScope::All, true).await;
    let with_every_episode = list(&db, tv_show).await;
    support::set_release_date(&db, episodes[2], &days_from_today(0)).await;
    let with_a_new_episode = list(&db, tv_show).await;

    assert_eq!(with_one_episode, [watcher("ada", false)]);
    assert_eq!(with_every_episode, [watcher("ada", true)]);
    assert_eq!(with_a_new_episode, [watcher("ada", false)]);
}

#[database_test]
async fn finished_a_book_they_marked_as_read(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let book = support::create_content(&db, ContentType::Book, "9000103", "Example", None).await;

    mark(&db, &ada, book, WatchedScope::All, true).await;

    assert_eq!(list(&db, book).await, [watcher("ada", true)]);
}

#[database_test]
async fn last_watched_an_episode_that_counts_and_come_in_that_order(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let (tv_show, episodes) = create_tv_show(&db, 3).await;
    let third_video = add_video(&db, MediaType::TvShowEpisode, episodes[2]).await;
    let monday: Timestamp = "2026-03-02T20:00:00Z".parse().unwrap();
    let tuesday = monday + 24.hours();
    let wednesday = tuesday + 24.hours();

    // Created out of order, so that only the query sorts them
    let joan = support::create_user(&db, "joan").await;
    let grace = support::create_user(&db, "grace").await;
    let ada = support::create_user(&db, "ada").await;
    for (user, first_watched_at, second_watched_at) in [
        (&ada, monday, monday),
        (&grace, tuesday, monday),
        (&joan, monday, tuesday),
    ] {
        mark(
            &db,
            user,
            tv_show,
            WatchedScope::Group { group_number: 1 },
            true,
        )
        .await;
        let third_episode = WatchedScope::Media {
            media_id: episodes[2],
        };
        mark(&db, user, tv_show, third_episode, false).await;
        set_last_watched_at(&db, user, episodes[0], first_watched_at).await;
        set_last_watched_at(&db, user, episodes[1], second_watched_at).await;
    }
    // She only tried this one, the last of all
    play(&context, &ada, third_video, 6).await;
    set_last_watched_at(&db, &ada, episodes[2], wednesday).await;

    let watchers = watch_progress::list_watchers(&db, tv_show).await.unwrap();

    let last_watched: Vec<_> = watchers
        .iter()
        .map(|watcher| (watcher.user.username.as_str(), watcher.last_watched_at))
        .collect();
    assert_eq!(
        last_watched,
        [("grace", tuesday), ("joan", tuesday), ("ada", monday)]
    );
}

#[database_test]
async fn stay_until_they_mark_it_as_not_watched_or_are_deleted(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let (movie, _, video) = create_movie(&db, "9000101").await;
    play(&context, &ada, video, 30).await;
    play(&context, &grace, video, 119).await;

    age_progress(&db, &ada, 91).await;
    continue_watching::hide(&context, ada.id, movie)
        .await
        .unwrap();
    let once_old_and_hidden = list(&db, movie).await;
    mark(&db, &ada, movie, WatchedScope::All, false).await;
    let once_marked_as_not_watched = list(&db, movie).await;
    sqlx::query!("DELETE FROM users WHERE id = $1", grace.id as UserId)
        .execute(&db)
        .await
        .unwrap();
    let once_deleted = list(&db, movie).await;

    assert_eq!(
        once_old_and_hidden,
        [watcher("grace", true), watcher("ada", false)]
    );
    assert_eq!(once_marked_as_not_watched, [watcher("grace", true)]);
    assert_eq!(once_deleted, []);
}
