//! Resuming, through `domain::playback`: the position it saves as a Media plays, where it then
//! starts, and what `domain::watch_progress` makes of it. Every video plays for 2 hours.

use std::time::Duration;

use futures_util::{FutureExt as _, StreamExt as _};
use sqlx::PgPool;
use watch_club::{
    AppContext,
    changes::Change,
    db::Pool,
    domain::{
        accounts::{preferences::Locale, users::CurrentUser},
        contents::{ContentId, ContentType, MediaId, MediaType},
        library::media_files::MediaFileId,
        playback::{self, Playback, PlaybackStart},
        watch_progress::{
            self, ContentWatchProgress, MediaWatchProgress, WatchStatus, WatchedScope,
        },
    },
};
use watch_club_test_macros::database_test;

use crate::support;

const fn minutes(count: u64) -> Duration {
    Duration::from_mins(count)
}

/// Saves a Content of the type, with its one Media in the Library in as many videos as Parts, and
/// returns it with its Media and its videos.
async fn create_in_library(
    db: &Pool,
    content_type: ContentType,
    media_type: MediaType,
    part_count: i32,
) -> (ContentId, MediaId, Vec<MediaFileId>) {
    let content_id = support::create_content(db, content_type, "9000101", "Example", None).await;
    let media_id = support::media_ids(db, content_id).await[0];
    let source_id = support::create_filesystem_source(db, media_type).await;
    let mut media_file_ids = Vec::new();
    for number in 1..=part_count {
        let path = format!("Example - pt{number}.mkv");
        let media_file_id = support::create_media_file(db, source_id, &path).await;
        support::hold_part(db, media_file_id, media_id, number).await;
        media_file_ids.push(media_file_id);
    }
    (content_id, media_id, media_file_ids)
}

/// Saves a Movie with one video, and returns it with its Media and its video.
async fn create_movie(db: &Pool) -> (ContentId, MediaId, MediaFileId) {
    let (movie, media_id, media_files) =
        create_in_library(db, ContentType::Movie, MediaType::Movie, 1).await;
    (movie, media_id, media_files[0])
}

/// Saves a TV Show with a season of released Episodes, none in the Library.
async fn create_tv_show(db: &Pool, episode_count: i32) -> (ContentId, Vec<MediaId>) {
    let tv_show =
        support::create_content(db, ContentType::TvShow, "9000102", "Example Show", None).await;
    let episodes = support::add_released_season(db, tv_show, episode_count).await;
    (tv_show, episodes)
}

/// Adds a video that holds the first Part of each of the Media.
async fn add_video(db: &Pool, media_type: MediaType, media_ids: &[MediaId]) -> MediaFileId {
    let source_id = support::create_filesystem_source(db, media_type).await;
    let media_file_id = support::create_media_file(db, source_id, "copy.mkv").await;
    for &media_id in media_ids {
        support::hold_part(db, media_file_id, media_id, 1).await;
    }
    media_file_id
}

/// Plays the Media File up to the position.
async fn play(
    context: &AppContext,
    user: &CurrentUser,
    media_file_id: MediaFileId,
    position: Duration,
) {
    playback::record_position(context, user.id, media_file_id, position)
        .await
        .unwrap();
}

/// Returns what the Player plays when the User opens the Media.
async fn open(db: &Pool, user: &CurrentUser, media_id: MediaId) -> Playback {
    playback::get_playback(db, user.id, media_id, Locale::EnUs)
        .await
        .unwrap()
}

/// Returns the User's progress in the Content.
async fn progress(db: &Pool, user: &CurrentUser, content_id: ContentId) -> ContentWatchProgress {
    watch_progress::progress_by_content(db, user.id, &[content_id])
        .await
        .unwrap()
        .remove(&content_id)
        .unwrap()
}

/// Marks the whole Content as watched by the User, or as not watched.
async fn mark(context: &AppContext, user: &CurrentUser, content_id: ContentId, is_watched: bool) {
    let scope = WatchedScope::All;
    watch_progress::mark(context, user.id, content_id, scope, is_watched)
        .await
        .unwrap();
}

#[database_test]
async fn resumes_a_movie_where_its_user_stopped_and_nobody_else(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let (movie, media_id, media_file_id) = create_movie(&db).await;

    play(&context, &ada, media_file_id, minutes(30)).await;

    let for_ada = progress(&db, &ada, movie).await;
    assert_eq!(for_ada.status, WatchStatus::InProgress);
    assert_eq!(for_ada.percent, Some(25));
    assert!(for_ada.next_media.unwrap().can_resume);
    assert_eq!(
        open(&db, &ada, media_id).await.media_to_play.start,
        Some(PlaybackStart {
            media_file_id,
            position: minutes(30),
        })
    );
    assert_eq!(
        progress(&db, &grace, movie).await.status,
        WatchStatus::NotStarted
    );
    assert_eq!(open(&db, &grace, media_id).await.media_to_play.start, None);
}

#[database_test]
async fn watches_a_movie_from_90_percent_then_keeps_it_watched_when_replayed(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (movie, media_id, media_file_id) = create_movie(&db).await;
    let just_before = minutes(107) + Duration::from_millis(59_999);

    play(&context, &ada, media_file_id, just_before).await;
    let before = progress(&db, &ada, movie).await;
    play(&context, &ada, media_file_id, minutes(108)).await;
    let finished = progress(&db, &ada, movie).await;
    let finished_start = open(&db, &ada, media_id).await.media_to_play.start;
    play(&context, &ada, media_file_id, minutes(5)).await;
    let replayed = progress(&db, &ada, movie).await;
    mark(&context, &ada, movie, true).await;
    let marked = progress(&db, &ada, movie).await;

    assert_eq!(
        (before.status, before.percent),
        (WatchStatus::InProgress, Some(89))
    );
    assert_eq!(
        (finished.status, finished.percent),
        (WatchStatus::Watched, None)
    );
    assert!(!finished.next_media.unwrap().can_resume);
    assert_eq!(finished_start, None);
    assert_eq!(
        (replayed.status, replayed.percent),
        (WatchStatus::Watched, Some(4))
    );
    assert!(replayed.next_media.unwrap().can_resume);
    assert_eq!(
        (marked.status, marked.percent),
        (WatchStatus::Watched, None)
    );
    assert!(!marked.next_media.unwrap().can_resume);
}

#[database_test]
async fn resumes_a_sports_event_in_its_second_file(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (event, media_id, media_files) =
        create_in_library(&db, ContentType::SportsEvent, MediaType::SportsEvent, 2).await;

    // The end of the first file is where the second one starts, not 90% of the Sports Event
    play(&context, &ada, media_files[0], minutes(120)).await;
    let after_the_first = open(&db, &ada, media_id).await.media_to_play.start;
    play(&context, &ada, media_files[1], minutes(60)).await;
    let in_the_second = open(&db, &ada, media_id).await;

    let start = |position| {
        Some(PlaybackStart {
            media_file_id: media_files[1],
            position,
        })
    };
    assert_eq!(after_the_first, start(Duration::ZERO));
    assert_eq!(in_the_second.media_to_play.start, start(minutes(60)));
    assert_eq!(in_the_second.media_to_play.media_files.len(), 2);
    assert_eq!(progress(&db, &ada, event).await.percent, Some(75));
}

#[database_test]
async fn moves_the_progress_of_both_episodes_of_a_file(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (tv_show, episodes) = create_tv_show(&db, 3).await;
    let first_two = add_video(&db, MediaType::TvShowEpisode, &episodes[..2]).await;
    let by_media = async || {
        watch_progress::progress_by_media(&db, ada.id, tv_show)
            .await
            .unwrap()
    };

    play(&context, &ada, first_two, minutes(60)).await;
    let halfway = by_media().await;
    let halfway_in_show = progress(&db, &ada, tv_show).await;
    play(&context, &ada, first_two, minutes(120)).await;
    let finished = by_media().await;
    let finished_in_show = progress(&db, &ada, tv_show).await;

    let both = |progress: MediaWatchProgress| {
        episodes[..2]
            .iter()
            .map(|&media_id| (media_id, progress))
            .collect()
    };
    assert_eq!(
        halfway,
        both(MediaWatchProgress {
            is_watched: false,
            percent: Some(50),
        })
    );
    assert_eq!(halfway_in_show.status, WatchStatus::InProgress);
    assert_eq!(halfway_in_show.percent, Some(0));
    assert_eq!(halfway_in_show.next_media.unwrap().id, episodes[1]);
    assert_eq!(
        finished,
        both(MediaWatchProgress {
            is_watched: true,
            percent: None,
        })
    );
    // Two of three Episodes, and the third is next
    assert_eq!(finished_in_show.percent, Some(66));
    assert_eq!(finished_in_show.next_media.unwrap().id, episodes[2]);
}

#[database_test]
async fn resumes_the_episode_last_played_whichever_was_marked_before(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (tv_show, episodes) = create_tv_show(&db, 3).await;
    let first = add_video(&db, MediaType::TvShowEpisode, &episodes[..1]).await;

    mark(&context, &ada, tv_show, true).await;
    play(&context, &ada, first, minutes(10)).await;

    let replayed = progress(&db, &ada, tv_show).await;
    let next_media = replayed.next_media.unwrap();
    assert_eq!(next_media.id, episodes[0]);
    assert!(next_media.can_resume);
    // Still watched, so it isn't in progress
    assert_eq!(
        (replayed.status, replayed.percent),
        (WatchStatus::Watched, None)
    );
}

#[database_test]
async fn keeps_playing_the_copy_last_played_even_once_watched(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (movie, media_id, oldest) = create_movie(&db).await;
    let other_copy = add_video(&db, MediaType::Movie, &[media_id]).await;
    let file_playing =
        async || open(&db, &ada, media_id).await.media_to_play.media_files[0].media_file_id;

    assert_eq!(file_playing().await, oldest);
    play(&context, &ada, other_copy, minutes(30)).await;
    assert_eq!(file_playing().await, other_copy);
    play(&context, &ada, other_copy, minutes(120)).await;
    assert_eq!(file_playing().await, other_copy);
    mark(&context, &ada, movie, true).await;
    assert_eq!(file_playing().await, other_copy);
    mark(&context, &ada, movie, false).await;
    assert_eq!(file_playing().await, oldest);
}

#[database_test]
async fn keeps_the_position_when_another_copy_replaces_the_file(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (_, media_id, replaced) = create_movie(&db).await;
    play(&context, &ada, replaced, minutes(30)).await;

    sqlx::query!(
        "DELETE FROM media_files WHERE id = $1",
        replaced as MediaFileId
    )
    .execute(&db)
    .await
    .unwrap();
    let new_copy = add_video(&db, MediaType::Movie, &[media_id]).await;

    assert_eq!(
        open(&db, &ada, media_id).await.media_to_play.start,
        Some(PlaybackStart {
            media_file_id: new_copy,
            position: minutes(30),
        })
    );
}

#[database_test]
async fn stops_before_a_released_episode_that_is_missing(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let (_, episodes) = create_tv_show(&db, 3).await;
    support::add_media_to_library(&db, episodes[0]).await;
    support::add_media_to_library(&db, episodes[2]).await;

    let first = open(&db, &ada, episodes[0]).await;
    let third = open(&db, &ada, episodes[2]).await;

    let next = first.next_episode.unwrap();
    assert_eq!((next.id, next.is_in_library), (episodes[1], false));
    // Previous only goes to what plays
    assert_eq!(third.previous_episode.unwrap().id, episodes[0]);
}

#[database_test]
async fn tells_the_users_apps_when_a_media_starts_passes_10_percent_or_is_watched(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let (movie, _, media_file_id) = create_movie(&db).await;
    let mut adas_changes = Box::pin(context.changes.subscribe(&ada));
    let mut graces_changes = Box::pin(context.changes.subscribe(&grace));

    for (position, tells) in [
        (1, true), // Starts
        (11, false),
        (12, true), // Passes 10%
        (60, false),
        (108, true), // Watched
        (110, false),
        (1, true), // Starts again
    ] {
        play(&context, &ada, media_file_id, minutes(position)).await;

        let change = tells.then_some(Change::WatchProgress { content_id: movie });
        let told = adas_changes.next().now_or_never().flatten();
        assert_eq!(told, change, "at {position} minutes");
    }
    assert_eq!(graces_changes.next().now_or_never(), None);
}

/// Returns the Media Files that follow this one of the Media, with their Media.
async fn files_after(
    db: &Pool,
    user: &CurrentUser,
    media_id: MediaId,
    media_file_id: MediaFileId,
    limit: usize,
) -> Vec<(MediaId, MediaFileId)> {
    playback::list_next_media_files(db, user.id, media_id, media_file_id, Locale::EnUs, limit)
        .await
        .unwrap()
        .into_iter()
        .map(|next| (next.media.id, next.media_file_id))
        .collect()
}

#[database_test]
async fn lists_the_episodes_that_follow_up_to_a_missing_one(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let (_, episodes) = create_tv_show(&db, 6).await;
    // One file holds the second and third Episodes, and the fifth is missing
    let first = add_video(&db, MediaType::TvShowEpisode, &episodes[..1]).await;
    let second_and_third = add_video(&db, MediaType::TvShowEpisode, &episodes[1..3]).await;
    let fourth = add_video(&db, MediaType::TvShowEpisode, &episodes[3..4]).await;
    add_video(&db, MediaType::TvShowEpisode, &episodes[5..]).await;

    let after_the_first = files_after(&db, &ada, episodes[0], first, 10).await;

    assert_eq!(
        after_the_first,
        [(episodes[1], second_and_third), (episodes[3], fourth)]
    );
    assert_eq!(
        files_after(&db, &ada, episodes[0], first, 1).await,
        after_the_first[..1]
    );
    assert_eq!(files_after(&db, &ada, episodes[3], fourth, 10).await, []);
}

#[database_test]
async fn lists_the_other_files_of_a_media_after_the_copy_that_plays(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (_, media_id, media_files) =
        create_in_library(&db, ContentType::SportsEvent, MediaType::SportsEvent, 2).await;
    // A newer copy of the first file, which wouldn't play by itself
    let playing = add_video(&db, MediaType::SportsEvent, &[media_id]).await;
    play(&context, &ada, media_files[1], minutes(30)).await;

    let next = playback::list_next_media_files(&db, ada.id, media_id, playing, Locale::EnUs, 10)
        .await
        .unwrap();

    assert_eq!(next.len(), 1);
    assert_eq!(next[0].media_file_id, media_files[1]);
    // It's one of two, and the User stopped in it
    assert_eq!(next[0].parts.len(), 1);
    assert_eq!(next[0].start, minutes(30));
    let unrelated = add_video(&db, MediaType::SportsEvent, &[]).await;
    assert_eq!(files_after(&db, &ada, media_id, unrelated, 10).await, []);
}
