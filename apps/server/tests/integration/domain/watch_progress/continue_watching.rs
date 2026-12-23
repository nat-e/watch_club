//! Continue Watching, through `domain::watch_progress::continue_watching`. Every video plays for 2
//! hours.

use std::time::Duration;

use futures_util::{FutureExt as _, StreamExt as _};
use sqlx::PgPool;
use watch_club::{
    AppContext,
    changes::Change,
    db::Pool,
    domain::{
        accounts::{preferences::Locale, users::CurrentUser},
        contents::{ContentId, ContentType, ExternalContentId, MediaId, MediaType},
        library::media_files::MediaFileId,
        playback,
        watch_progress::{
            self, NextMedia, WatchedScope,
            continue_watching::{self, ContinueWatchingContent, ContinueWatchingItem, HideError},
        },
    },
};
use watch_club_test_macros::database_test;

use super::days_from_today;
use crate::support;

/// Saves a Movie in the Library, and returns it with its Media and its video.
async fn create_movie(db: &Pool, tmdb_id: &str) -> (ContentId, MediaId, MediaFileId) {
    let movie =
        support::create_content(db, ContentType::Movie, tmdb_id, "Example Movie", None).await;
    let media_id = support::media_ids(db, movie).await[0];
    let media_file_id = add_video(db, MediaType::Movie, media_id).await;
    (movie, media_id, media_file_id)
}

/// Saves a TV Show with a season of released Episodes, none in the Library.
async fn create_tv_show(db: &Pool, episode_count: i32) -> (ContentId, Vec<MediaId>) {
    let tv_show =
        support::create_content(db, ContentType::TvShow, "9000104", "Example Show", None).await;
    let episodes = support::add_released_season(db, tv_show, episode_count).await;
    (tv_show, episodes)
}

/// Adds a video of the Media to the Library.
async fn add_video(db: &Pool, media_type: MediaType, media_id: MediaId) -> MediaFileId {
    let source_id = support::create_filesystem_source(db, media_type).await;
    let media_file_id = support::create_media_file(db, source_id, "example.mkv").await;
    support::hold_part(db, media_file_id, media_id, 1).await;
    media_file_id
}

/// Plays the Media File up to this minute.
async fn play(context: &AppContext, user: &CurrentUser, media_file_id: MediaFileId, minute: u64) {
    let position = Duration::from_mins(minute);
    playback::record_position(context, user.id, media_file_id, position)
        .await
        .unwrap();
}

/// Marks what the scope names in the Content as watched by the User.
async fn mark_watched(
    context: &AppContext,
    user: &CurrentUser,
    content_id: ContentId,
    scope: WatchedScope,
) {
    watch_progress::mark(context, user.id, content_id, scope, true)
        .await
        .unwrap();
}

/// Moves everything the User watched that many days back.
async fn age_progress(db: &Pool, user: &CurrentUser, days: i32) {
    sqlx::query!(
        r#"
        UPDATE watch_progress
        SET last_watched_at = last_watched_at - make_interval(days => $2)
        WHERE user_id = $1
        "#,
        user.id as _,
        days,
    )
    .execute(db)
    .await
    .unwrap();
}

/// Returns the User's Continue Watching.
async fn list(db: &Pool, user: &CurrentUser) -> Vec<ContinueWatchingItem> {
    continue_watching::list(db, user.id, Locale::EnUs)
        .await
        .unwrap()
}

/// Returns the Contents in the User's Continue Watching.
async fn listed_content_ids(db: &Pool, user: &CurrentUser) -> Vec<ContentId> {
    let items = list(db, user).await;
    items.iter().map(|item| item.content.id).collect()
}

#[database_test]
async fn lists_a_movie_from_10_percent_for_its_user_only(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let (movie, media_id, video) = create_movie(&db, "9000101").await;
    let just_before = Duration::from_mins(12) - Duration::from_millis(1);

    playback::record_position(&context, ada.id, video, just_before)
        .await
        .unwrap();
    let before = list(&db, &ada).await;
    play(&context, &ada, video, 12).await;

    assert_eq!(before, []);
    assert_eq!(
        list(&db, &ada).await,
        [ContinueWatchingItem {
            content: ContinueWatchingContent {
                id: movie,
                external_content_id: ExternalContentId::parse(ContentType::Movie, "9000101")
                    .unwrap(),
                title: "Example Movie".to_owned(),
                poster: None,
                backdrop: None,
            },
            next_media: NextMedia {
                id: media_id,
                group_number: None,
                number_in_group: None,
                is_in_library: true,
                can_resume: true,
            },
            percent: Some(10),
            seconds_left: Some(108 * 60),
        }]
    );
    assert_eq!(list(&db, &grace).await, []);
}

#[database_test]
async fn leaves_out_a_finished_movie_until_its_replayed(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (movie, _, video) = create_movie(&db, "9000101").await;

    play(&context, &ada, video, 119).await;
    let finished = listed_content_ids(&db, &ada).await;
    play(&context, &ada, video, 6).await;
    let barely_replayed = listed_content_ids(&db, &ada).await;
    play(&context, &ada, video, 18).await;
    let replayed = listed_content_ids(&db, &ada).await;

    assert_eq!(finished, []);
    assert_eq!(barely_replayed, []);
    assert_eq!(replayed, [movie]);
}

#[database_test]
async fn drops_a_content_90_days_after_its_last_watched(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (movie, _, video) = create_movie(&db, "9000101").await;
    play(&context, &ada, video, 18).await;

    age_progress(&db, &ada, 89).await;
    let after_89_days = listed_content_ids(&db, &ada).await;
    age_progress(&db, &ada, 1).await;
    let after_90_days = listed_content_ids(&db, &ada).await;

    assert_eq!(after_89_days, [movie]);
    assert_eq!(after_90_days, []);
}

#[database_test]
async fn keeps_a_movie_whose_file_is_removed(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (movie, _, video) = create_movie(&db, "9000101").await;
    play(&context, &ada, video, 30).await;

    sqlx::query!(
        "DELETE FROM media_files WHERE id = $1",
        video as MediaFileId
    )
    .execute(&db)
    .await
    .unwrap();

    let items = list(&db, &ada).await;
    assert_eq!(items[0].content.id, movie);
    assert_eq!(items[0].percent, Some(25));
    assert!(!items[0].next_media.is_in_library);
}

#[database_test]
async fn lists_a_tv_show_in_progress_with_its_next_episode_even_missing(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (tv_show, episodes) = create_tv_show(&db, 3).await;
    let first = add_video(&db, MediaType::TvShowEpisode, episodes[0]).await;

    play(&context, &ada, first, 6).await;
    let once_tried = listed_content_ids(&db, &ada).await;
    play(&context, &ada, first, 119).await;
    let once_watched = list(&db, &ada).await;

    assert_eq!(once_tried, []);
    assert_eq!(once_watched.len(), 1);
    assert_eq!(once_watched[0].content.id, tv_show);
    assert_eq!(once_watched[0].next_media.id, episodes[1]);
    assert!(!once_watched[0].next_media.is_in_library);
    assert_eq!(once_watched[0].percent, None);
    assert_eq!(once_watched[0].seconds_left, None);
}

#[database_test]
async fn lists_a_finished_tv_show_only_while_an_episode_is_out_or_replayed(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (tv_show, episodes) = create_tv_show(&db, 3).await;
    let first = add_video(&db, MediaType::TvShowEpisode, episodes[0]).await;
    support::set_release_date(&db, episodes[2], &days_from_today(1)).await;

    mark_watched(&context, &ada, tv_show, WatchedScope::All).await;
    let finished = listed_content_ids(&db, &ada).await;
    play(&context, &ada, first, 18).await;
    let replayed = list(&db, &ada).await;
    play(&context, &ada, first, 119).await;
    let between_two = listed_content_ids(&db, &ada).await;
    support::set_release_date(&db, episodes[2], &days_from_today(0)).await;
    let with_a_new_episode = listed_content_ids(&db, &ada).await;

    assert_eq!(finished, []);
    assert_eq!(replayed[0].next_media.id, episodes[0]);
    assert_eq!(replayed[0].percent, Some(15));
    assert_eq!(between_two, []);
    assert_eq!(with_a_new_episode, [tv_show]);
}

#[database_test]
async fn lists_the_last_watched_first_and_never_a_book(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (first_movie, _, first_video) = create_movie(&db, "9000101").await;
    let (second_movie, _, second_video) = create_movie(&db, "9000102").await;
    let (tv_show, episodes) = create_tv_show(&db, 2).await;
    let book = support::create_content(&db, ContentType::Book, "9000103", "Example", None).await;

    play(&context, &ada, first_video, 30).await;
    play(&context, &ada, second_video, 30).await;
    let media_id = episodes[0];
    mark_watched(&context, &ada, tv_show, WatchedScope::Media { media_id }).await;
    play(&context, &ada, first_video, 31).await;
    mark_watched(&context, &ada, book, WatchedScope::All).await;

    assert_eq!(
        listed_content_ids(&db, &ada).await,
        [first_movie, tv_show, second_movie]
    );
}

#[database_test]
async fn hides_a_tv_show_until_its_played_again(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let (tv_show, episodes) = create_tv_show(&db, 3).await;
    let first = add_video(&db, MediaType::TvShowEpisode, episodes[0]).await;
    play(&context, &ada, first, 30).await;
    play(&context, &grace, first, 30).await;
    let mut adas_changes = Box::pin(context.changes.subscribe(&ada));
    let change = Change::WatchProgress {
        content_id: tv_show,
    };

    // Twice, as from two devices
    for _ in 0..2 {
        continue_watching::hide(&context, ada.id, tv_show)
            .await
            .unwrap();
        assert_eq!(adas_changes.next().await, Some(change));
    }
    let hidden = listed_content_ids(&db, &ada).await;
    let media_id = episodes[1];
    mark_watched(&context, &ada, tv_show, WatchedScope::Media { media_id }).await;
    assert_eq!(adas_changes.next().await, Some(change));
    let once_marked = listed_content_ids(&db, &ada).await;
    // Neither starts it nor passes 10%, yet the User's apps show it again
    play(&context, &ada, first, 31).await;
    assert_eq!(adas_changes.next().await, Some(change));
    let once_played = listed_content_ids(&db, &ada).await;
    play(&context, &ada, first, 32).await;

    assert_eq!(hidden, []);
    assert_eq!(once_marked, []);
    assert_eq!(once_played, [tv_show]);
    assert_eq!(adas_changes.next().now_or_never(), None);
    assert_eq!(listed_content_ids(&db, &grace).await, [tv_show]);
}

#[database_test]
async fn refuses_to_hide_an_unknown_content(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (movie, ..) = create_movie(&db, "9000101").await;
    sqlx::query!("DELETE FROM contents WHERE id = $1", movie as ContentId)
        .execute(&db)
        .await
        .unwrap();
    let mut changes = Box::pin(context.changes.subscribe(&ada));

    let result = continue_watching::hide(&context, ada.id, movie).await;

    assert!(matches!(result, Err(HideError::NotFound)));
    assert_eq!(changes.next().now_or_never(), None);
}
