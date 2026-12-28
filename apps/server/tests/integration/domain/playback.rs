//! What plays, through `domain::playback`: the Versions of a Media, what comes before and after a
//! Media File, the position it saves as one plays, where it then starts, and what
//! `domain::watch_progress` makes of it. Every video plays for 2 hours. `markers` has the tests of what
//! the videos hold.

mod markers;

use std::{future::ready, time::Duration};

use futures_util::{FutureExt as _, StreamExt as _};
use sqlx::PgPool;
use watch_club::{
    AppContext,
    changes::Change,
    db::Pool,
    domain::{
        accounts::{preferences::Locale, users::CurrentUser},
        contents::{ContentId, ContentType, MediaId, MediaType},
        library::media_files::{self, MediaFileId, TextTrackCorrection},
        playback::{
            self, GetPlaybackError, LastPlaying, MarkerKind, MediaFileToOpen, NeighboringFile,
            Playback, PlayingTracks, RecordPositionError, StartFrom,
        },
        playback_sessions,
        sources::SourceId,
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
        support::create_tracks(db, media_file_id, 1080, &["en"], &[]).await;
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
    support::create_tracks(db, media_file_id, 1080, &["en"], &[]).await;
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

/// Returns what the Player plays when the User presses Play on the Media File.
async fn open(db: &Pool, user: &CurrentUser, media_file_id: MediaFileId) -> Playback {
    playback::get_playback(db, user, pressed_play_on(media_file_id))
        .await
        .unwrap()
}

/// Returns the Media File as the User opens it when they press Play.
const fn pressed_play_on(media_file_id: MediaFileId) -> MediaFileToOpen {
    MediaFileToOpen {
        media_file_id,
        start_from: StartFrom::LastPosition,
        last_playing: None,
        is_for_chromecast: false,
    }
}

/// Returns where the Media File starts when the User opens it.
async fn start_of(db: &Pool, user: &CurrentUser, media_file_id: MediaFileId) -> Duration {
    open(db, user, media_file_id).await.start
}

/// Returns the Media File, unless it's a missing Episode.
fn file_of(neighbor: Option<NeighboringFile>) -> Option<MediaFileId> {
    neighbor.and_then(|neighbor| neighbor.media_file_id)
}

/// Returns the Media Files that Play offers for the Media, the one to suggest first.
async fn versions(db: &Pool, user: &CurrentUser, media_id: MediaId) -> Vec<MediaFileId> {
    playback::list_versions(db, user.id, media_id)
        .await
        .unwrap()
        .into_iter()
        .map(|version| version.media_file_id)
        .collect()
}

/// Adds a video of this height that holds these Parts, each with its Media.
async fn add_video_of_height(
    db: &Pool,
    source_id: SourceId,
    height: i32,
    parts: &[(MediaId, i32)],
) -> MediaFileId {
    let path = format!("{height}p of {parts:?}.mkv");
    let media_file_id = support::create_media_file(db, source_id, &path).await;
    support::create_tracks(db, media_file_id, height, &["en"], &[]).await;
    for &(media_id, number) in parts {
        support::hold_part(db, media_file_id, media_id, number).await;
    }
    media_file_id
}

async fn delete_media_file(db: &Pool, media_file_id: MediaFileId) {
    sqlx::query!(
        "DELETE FROM media_files WHERE id = $1",
        media_file_id as MediaFileId
    )
    .execute(db)
    .await
    .unwrap();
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
    let (movie, _, media_file_id) = create_movie(&db).await;

    play(&context, &ada, media_file_id, minutes(30)).await;

    let for_ada = progress(&db, &ada, movie).await;
    assert_eq!(for_ada.status, WatchStatus::InProgress);
    assert_eq!(for_ada.percent, Some(25));
    assert!(for_ada.next_media.unwrap().can_resume);
    assert_eq!(start_of(&db, &ada, media_file_id).await, minutes(30));
    assert_eq!(
        progress(&db, &grace, movie).await.status,
        WatchStatus::NotStarted
    );
    assert_eq!(start_of(&db, &grace, media_file_id).await, Duration::ZERO);
}

#[database_test]
async fn watches_a_movie_from_90_percent_then_keeps_it_watched_when_replayed(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (movie, _, media_file_id) = create_movie(&db).await;
    let just_before = minutes(107) + Duration::from_millis(59_999);

    play(&context, &ada, media_file_id, just_before).await;
    let before = progress(&db, &ada, movie).await;
    play(&context, &ada, media_file_id, minutes(108)).await;
    let finished = progress(&db, &ada, movie).await;
    let finished_start = start_of(&db, &ada, media_file_id).await;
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
    assert_eq!(finished_start, Duration::ZERO);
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
    let after_the_first = versions(&db, &ada, media_id).await;
    let percent_after_the_first = progress(&db, &ada, event).await.percent;
    play(&context, &ada, media_files[1], minutes(60)).await;
    let in_the_second = open(&db, &ada, media_files[1]).await;

    assert_eq!(after_the_first, media_files[1..]);
    assert_eq!(percent_after_the_first, Some(50));
    assert_eq!(versions(&db, &ada, media_id).await, media_files[1..]);
    assert_eq!(in_the_second.start, minutes(60));
    // The whole Sports Event is in two files, so its title names the Part
    assert_eq!(in_the_second.playing.parts[0].number, 2);
    assert_eq!(start_of(&db, &ada, media_files[0]).await, Duration::ZERO);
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
async fn suggests_the_copy_last_played_even_once_watched(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (movie, media_id, oldest) = create_movie(&db).await;
    let other_copy = add_video(&db, MediaType::Movie, &[media_id]).await;
    let mut changes = Box::pin(context.changes.subscribe(&ada));

    let suggested = async || versions(&db, &ada, media_id).await[0];
    assert_eq!(suggested().await, oldest);
    // Asking plays nothing
    assert_eq!(changes.next().now_or_never(), None);
    let session = playback_sessions::get_playback_session(&context, &ada).await;
    assert_eq!(session.unwrap(), None);

    play(&context, &ada, other_copy, minutes(30)).await;
    assert_eq!(suggested().await, other_copy);
    play(&context, &ada, other_copy, minutes(120)).await;
    assert_eq!(suggested().await, other_copy);
    mark(&context, &ada, movie, true).await;
    assert_eq!(suggested().await, other_copy);
    mark(&context, &ada, movie, false).await;
    assert_eq!(suggested().await, oldest);
}

#[database_test]
async fn suggests_the_best_version_once_the_last_file_played_is_deleted(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let movie = support::create_content(&db, ContentType::Movie, "9000101", "Example", None).await;
    let media_id = support::media_ids(&db, movie).await[0];
    let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
    let part = [(media_id, 1)];
    let in_sd = add_video_of_height(&db, source_id, 480, &part).await;
    let in_4k = add_video_of_height(&db, source_id, 2160, &part).await;
    let in_720p = add_video_of_height(&db, source_id, 720, &part).await;
    play(&context, &ada, in_720p, minutes(30)).await;
    let suggested_first = versions(&db, &ada, media_id).await;

    delete_media_file(&db, in_720p).await;

    assert_eq!(suggested_first, [in_720p, in_4k, in_sd]);
    assert_eq!(versions(&db, &ada, media_id).await, [in_4k, in_sd]);
}

/// Returns the User's progress in a Media of the Content they started.
async fn progress_in(
    db: &Pool,
    user: &CurrentUser,
    content_id: ContentId,
    media_id: MediaId,
) -> MediaWatchProgress {
    watch_progress::progress_by_media(db, user.id, content_id)
        .await
        .unwrap()[&media_id]
}

const WATCHED: MediaWatchProgress = MediaWatchProgress {
    is_watched: true,
    percent: None,
};

const fn stopped_at(percent: u8) -> MediaWatchProgress {
    MediaWatchProgress {
        is_watched: false,
        percent: Some(percent),
    }
}

#[database_test]
async fn is_watched_from_the_start_of_its_credits(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (tv_show, episodes) = create_tv_show(&db, 1).await;
    let media_file_id = add_video(&db, MediaType::TvShowEpisode, &episodes).await;
    // At 80% of its 2 hours
    let (just_before, credits_start) = (Duration::from_millis(5_759_999), minutes(96));
    let markers = [
        (MarkerKind::Intro, 0.0, 60.0),
        (MarkerKind::Credits, 5760.0, 7200.0),
    ];
    support::create_markers(&db, media_file_id, &markers).await;
    let progress_at = async |position| {
        play(&context, &ada, media_file_id, position).await;
        progress_in(&db, &ada, tv_show, episodes[0]).await
    };

    assert_eq!(progress_at(just_before).await, stopped_at(79));
    assert_eq!(progress_at(credits_start).await, WATCHED);
    assert_eq!(progress_at(minutes(100)).await, WATCHED);
}

#[database_test]
async fn is_watched_from_90_percent_without_credits_or_before_them(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (tv_show, episodes) = create_tv_show(&db, 2).await;
    let without_credits = add_video(&db, MediaType::TvShowEpisode, &episodes[..1]).await;
    let with_late_credits = add_video(&db, MediaType::TvShowEpisode, &episodes[1..]).await;
    // At 95% of its 2 hours
    support::create_markers(
        &db,
        with_late_credits,
        &[(MarkerKind::Credits, 6840.0, 7200.0)],
    )
    .await;

    for (media_file_id, episode) in [
        (without_credits, episodes[0]),
        (with_late_credits, episodes[1]),
    ] {
        play(&context, &ada, media_file_id, minutes(107)).await;
        let before = progress_in(&db, &ada, tv_show, episode).await;
        play(&context, &ada, media_file_id, minutes(108)).await;
        let from_90_percent = progress_in(&db, &ada, tv_show, episode).await;

        assert_eq!(before, stopped_at(89));
        assert_eq!(from_90_percent, WATCHED);
    }
}

#[database_test]
async fn only_counts_the_credits_of_the_last_file_of_a_media(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (movie, media_id, media_files) =
        create_in_library(&db, ContentType::Movie, MediaType::Movie, 2).await;
    for &media_file_id in &media_files {
        support::create_markers(&db, media_file_id, &[(MarkerKind::Credits, 5400.0, 7200.0)]).await;
    }
    let progress_at = async |media_file_id, position| {
        play(&context, &ada, media_file_id, position).await;
        progress_in(&db, &ada, movie, media_id).await
    };

    assert_eq!(
        progress_at(media_files[0], minutes(96)).await,
        stopped_at(40)
    );
    // Its end is the beginning of the second
    assert_eq!(
        progress_at(media_files[0], minutes(120)).await,
        stopped_at(50)
    );
    assert_eq!(progress_at(media_files[1], minutes(90)).await, WATCHED);
}

#[database_test]
async fn makes_both_episodes_of_a_file_watched_from_its_credits(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (tv_show, episodes) = create_tv_show(&db, 2).await;
    let media_file_id = add_video(&db, MediaType::TvShowEpisode, &episodes).await;
    support::create_markers(&db, media_file_id, &[(MarkerKind::Credits, 5760.0, 7200.0)]).await;

    play(&context, &ada, media_file_id, minutes(96)).await;

    for episode in episodes {
        assert_eq!(progress_in(&db, &ada, tv_show, episode).await, WATCHED);
    }
}

#[database_test]
async fn ignores_the_credits_of_a_file_that_changed_since_its_search(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (movie, media_id, media_file_id) = create_movie(&db).await;
    support::create_markers(&db, media_file_id, &[(MarkerKind::Credits, 5760.0, 7200.0)]).await;
    sqlx::query!(
        "UPDATE media_files SET size = size + 1 WHERE id = $1",
        media_file_id as MediaFileId,
    )
    .execute(&db)
    .await
    .unwrap();

    play(&context, &ada, media_file_id, minutes(96)).await;

    let progress = progress_in(&db, &ada, movie, media_id).await;
    assert_eq!(progress, stopped_at(80));
}

#[database_test]
async fn saves_no_position_in_a_file_that_holds_no_media(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let unmatched = add_video(&db, MediaType::Movie, &[]).await;

    let recorded = playback::record_position(&context, ada.id, unmatched, minutes(30)).await;

    assert!(
        matches!(recorded, Err(RecordPositionError::NotFound)),
        "{recorded:?}"
    );
}

#[database_test]
async fn offers_a_whole_media_beside_its_first_part_but_not_to_resume_in_the_second(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let event = support::create_content(
        &db,
        ContentType::SportsEvent,
        "9000103",
        "Example Cup",
        None,
    )
    .await;
    let media_id = support::media_ids(&db, event).await[0];
    let source_id = support::create_filesystem_source(&db, MediaType::SportsEvent).await;
    let whole = add_video_of_height(&db, source_id, 1080, &[(media_id, 1), (media_id, 2)]).await;
    let first = add_video_of_height(&db, source_id, 720, &[(media_id, 1)]).await;
    let second = add_video_of_height(&db, source_id, 720, &[(media_id, 2)]).await;

    assert_eq!(versions(&db, &ada, media_id).await, [whole, first]);
    let playing_first = open(&db, &ada, first).await;
    assert_eq!(file_of(playing_first.next), Some(second));
    assert_eq!(file_of(open(&db, &ada, second).await.previous), Some(first));
    assert_eq!(open(&db, &ada, whole).await.playing.parts, []);

    play(&context, &ada, second, minutes(60)).await;
    // The first Part's length counts
    assert_eq!(progress(&db, &ada, event).await.percent, Some(75));
    assert_eq!(versions(&db, &ada, media_id).await, [second]);

    // Another file of the same Part resumes at the same position
    play(&context, &grace, first, minutes(60)).await;
    assert_eq!(progress(&db, &grace, event).await.percent, Some(25));
    assert_eq!(start_of(&db, &grace, whole).await, minutes(60));
    assert_eq!(start_of(&db, &grace, second).await, Duration::ZERO);
}

#[database_test]
async fn follows_the_definition_through_the_episodes(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (_, episodes) = create_tv_show(&db, 5).await;
    let source_id = support::create_filesystem_source(&db, MediaType::TvShowEpisode).await;
    let mut in_sd = Vec::new();
    let mut in_720p = Vec::new();
    // The third Episode is only in SD
    for (index, &episode) in episodes[..4].iter().enumerate() {
        in_sd.push(add_video_of_height(&db, source_id, 480, &[(episode, 1)]).await);
        if index != 2 {
            in_720p.push(add_video_of_height(&db, source_id, 720, &[(episode, 1)]).await);
        }
    }
    let in_4k_and_720p = [
        add_video_of_height(&db, source_id, 2160, &[(episodes[4], 1)]).await,
        add_video_of_height(&db, source_id, 720, &[(episodes[4], 1)]).await,
    ];

    assert_eq!(
        files_after(&db, &ada, in_720p[0], 10).await,
        [in_720p[1], in_sd[2], in_sd[3], in_4k_and_720p[1]]
    );

    // An Episode never started follows the last one played
    assert_eq!(
        versions(&db, &ada, episodes[1]).await,
        [in_720p[1], in_sd[1]]
    );
    play(&context, &ada, in_sd[0], minutes(119)).await;
    assert_eq!(
        versions(&db, &ada, episodes[1]).await,
        [in_sd[1], in_720p[1]]
    );
    assert_eq!(
        versions(&db, &ada, episodes[4]).await,
        [in_4k_and_720p[1], in_4k_and_720p[0]]
    );
}

#[database_test]
async fn goes_around_a_file_of_two_episodes_and_starts_where_either_stopped(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (_, episodes) = create_tv_show(&db, 4).await;
    let first = add_video(&db, MediaType::TvShowEpisode, &episodes[..1]).await;
    let second_and_third = add_video(&db, MediaType::TvShowEpisode, &episodes[1..3]).await;
    let fourth = add_video(&db, MediaType::TvShowEpisode, &episodes[3..]).await;

    let playing = open(&db, &ada, second_and_third).await;
    let held: Vec<MediaId> = playing.playing.media.iter().map(|media| media.id).collect();
    assert_eq!(held, episodes[1..3]);
    assert_eq!(file_of(playing.previous), Some(first));
    assert_eq!(file_of(playing.next), Some(fourth));
    for media_id in &episodes[1..3] {
        assert_eq!(versions(&db, &ada, *media_id).await, [second_and_third]);
    }

    play(&context, &ada, second_and_third, minutes(60)).await;
    assert_eq!(start_of(&db, &ada, second_and_third).await, minutes(60));
    // Only the third Episode still has a position
    let scope = WatchedScope::Media {
        media_id: episodes[1],
    };
    let tv_show = playing.playing.content.id;
    watch_progress::mark(&context, ada.id, tv_show, scope, true)
        .await
        .unwrap();
    assert_eq!(start_of(&db, &ada, second_and_third).await, minutes(60));
}

#[database_test]
async fn keeps_the_position_when_another_copy_replaces_the_file(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (_, media_id, replaced) = create_movie(&db).await;
    play(&context, &ada, replaced, minutes(30)).await;

    delete_media_file(&db, replaced).await;
    let new_copy = add_video(&db, MediaType::Movie, &[media_id]).await;

    assert_eq!(start_of(&db, &ada, new_copy).await, minutes(30));
    let gone = playback::get_playback(&db, &ada, pressed_play_on(replaced)).await;
    assert!(
        matches!(gone, Err(GetPlaybackError::NotInLibrary)),
        "{gone:?}"
    );
}

#[database_test]
async fn stops_before_a_released_episode_that_is_missing(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let (_, episodes) = create_tv_show(&db, 3).await;
    let first = add_video(&db, MediaType::TvShowEpisode, &episodes[..1]).await;
    let third = add_video(&db, MediaType::TvShowEpisode, &episodes[2..]).await;

    let next = open(&db, &ada, first).await.next.unwrap();

    assert_eq!((next.media[0].id, next.media_file_id), (episodes[1], None));
    // Previous only goes to what plays
    assert_eq!(file_of(open(&db, &ada, third).await.previous), Some(first));
}

#[database_test]
async fn skips_an_episode_neither_released_nor_here_and_ends_with_the_specials(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let tv_show =
        support::create_content(&db, ContentType::TvShow, "9000102", "Example Show", None).await;
    let episodes = support::add_episodes(
        &db,
        tv_show,
        &[
            (0, 1, "Special"),
            (1, 1, "One"),
            (1, 2, "Two"),
            (1, 3, "Three"),
        ],
    )
    .await;
    let special = add_video(&db, MediaType::TvShowEpisode, &episodes[..1]).await;
    let first = add_video(&db, MediaType::TvShowEpisode, &episodes[1..2]).await;
    let third = add_video(&db, MediaType::TvShowEpisode, &episodes[3..]).await;

    assert_eq!(files_after(&db, &ada, first, 10).await, [third, special]);
    assert_eq!(open(&db, &ada, special).await.next, None);
    assert_eq!(open(&db, &ada, first).await.previous, None);
}

#[database_test]
async fn tells_the_users_apps_when_a_media_starts_passes_10_percent_or_is_watched(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let (movie, _, media_file_id) = create_movie(&db).await;
    // The Activity Feed tells everyone something else
    let progress_changes = |user| {
        let changes = context.changes.subscribe(user);
        Box::pin(changes.filter(|change| ready(matches!(change, Change::WatchProgress { .. }))))
    };
    let mut adas_changes = progress_changes(&ada);
    let mut graces_changes = progress_changes(&grace);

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

/// Returns the Media Files that a TV plays after this one, and checks that Next goes to the same ones
/// in the Player.
async fn files_after(
    db: &Pool,
    user: &CurrentUser,
    media_file_id: MediaFileId,
    limit: usize,
) -> Vec<MediaFileId> {
    let on_tv: Vec<MediaFileId> =
        playback::list_next_media_files(db, media_file_id, Locale::EnUs, limit)
            .await
            .unwrap()
            .into_iter()
            .map(|next| next.media_file_id)
            .collect();

    let mut in_player = Vec::new();
    let mut playing = media_file_id;
    while in_player.len() < limit
        && let Some(next) = file_of(open(db, user, playing).await.next)
    {
        in_player.push(next);
        playing = next;
    }
    assert_eq!(on_tv, in_player);
    on_tv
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

    let after_the_first = files_after(&db, &ada, first, 10).await;

    assert_eq!(after_the_first, [second_and_third, fourth]);
    assert_eq!(files_after(&db, &ada, first, 1).await, [second_and_third]);
    assert_eq!(files_after(&db, &ada, fourth, 10).await, []);
}

#[database_test]
async fn moves_to_the_beginning_of_an_episode_in_two_files_but_resumes_in_the_second(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let (_, episodes) = create_tv_show(&db, 3).await;
    let source_id = support::create_filesystem_source(&db, MediaType::TvShowEpisode).await;
    let first = add_video_of_height(&db, source_id, 1080, &[(episodes[0], 1)]).await;
    let second_part_1 = add_video_of_height(&db, source_id, 1080, &[(episodes[1], 1)]).await;
    let second_part_2 = add_video_of_height(&db, source_id, 1080, &[(episodes[1], 2)]).await;
    let third = add_video_of_height(&db, source_id, 1080, &[(episodes[2], 1)]).await;
    let start_from = async |start_from| {
        let opened = MediaFileToOpen {
            start_from,
            ..pressed_play_on(second_part_2)
        };
        playback::get_playback(&db, &ada, opened)
            .await
            .unwrap()
            .start
    };

    play(&context, &ada, second_part_2, minutes(30)).await;

    assert_eq!(
        files_after(&db, &ada, first, 10).await,
        [second_part_1, second_part_2, third]
    );
    let before_the_third = open(&db, &ada, third).await.previous;
    assert_eq!(file_of(before_the_third), Some(second_part_1));
    assert_eq!(versions(&db, &ada, episodes[1]).await, [second_part_2]);
    assert_eq!(start_from(StartFrom::LastPosition).await, minutes(30));
    assert_eq!(start_from(StartFrom::Beginning).await, Duration::ZERO);
}

#[database_test]
async fn lists_the_other_parts_after_the_copy_that_plays(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let (_, media_id, media_files) =
        create_in_library(&db, ContentType::SportsEvent, MediaType::SportsEvent, 2).await;
    let playing = add_video(&db, MediaType::SportsEvent, &[media_id]).await;

    let next = playback::list_next_media_files(&db, playing, Locale::EnUs, 10)
        .await
        .unwrap();

    assert_eq!(next.len(), 1);
    assert_eq!(next[0].media_file_id, media_files[1]);
    // It's one of two
    assert_eq!(next[0].parts.len(), 1);
    let unmatched = add_video(&db, MediaType::SportsEvent, &[]).await;
    assert_eq!(
        playback::list_next_media_files(&db, unmatched, Locale::EnUs, 10)
            .await
            .unwrap(),
        []
    );
}

#[database_test]
async fn doesnt_keep_the_language_between_two_unmatched_files(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let (_, movie, _) = create_movie(&db).await;
    let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
    let mut media_file_ids = Vec::new();
    for path in ["last.mkv", "unmatched.mkv", "matched.mkv"] {
        let media_file_id = support::create_media_file(&db, source_id, path).await;
        support::create_tracks(&db, media_file_id, 1080, &["en", "fr"], &[]).await;
        media_file_ids.push(media_file_id);
    }
    let [last, unmatched, matched] = media_file_ids[..] else {
        unreachable!("three files were saved");
    };
    support::hold_part(&db, matched, movie, 1).await;
    let last_video = media_files::get_video(&db, last).await.unwrap().unwrap();
    let last_in_french = LastPlaying {
        media_file_id: last,
        tracks: PlayingTracks {
            audio_track_id: Some(last_video.audio_tracks[1].id),
            text_track_id: None,
        },
    };
    let opened_after_last = async |media_file_id| {
        let opened = MediaFileToOpen {
            last_playing: Some(last_in_french),
            ..pressed_play_on(media_file_id)
        };
        playback::get_playback(&db, &ada, opened).await
    };

    // An Unmatched file doesn't play
    let refused = opened_after_last(unmatched).await;
    assert!(
        matches!(refused, Err(GetPlaybackError::NotInLibrary)),
        "{refused:?}"
    );

    // One that played before isn't of the same Content as a matched file
    let opened = opened_after_last(matched).await.unwrap();
    let preferred = open(&db, &ada, matched).await.starting_tracks;
    assert_eq!(opened.starting_tracks, preferred);
    assert_ne!(preferred.audio_track_id, Some(opened.audio_tracks[1].id));
}

#[database_test]
async fn goes_on_with_the_very_same_tracks_of_the_same_file(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let (_, media_id, _) = create_movie(&db).await;
    let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
    let media_file_id = support::create_media_file(&db, source_id, "French twice.mkv").await;
    support::hold_part(&db, media_file_id, media_id, 1).await;
    // Two Audio Tracks in French, of which the language alone would pick the first
    support::create_tracks(&db, media_file_id, 1080, &["en", "fr", "fr"], &["en", "fr"]).await;
    let offered = open(&db, &ada, media_file_id).await;
    let picked = PlayingTracks {
        audio_track_id: Some(offered.audio_tracks[2].id),
        text_track_id: Some(offered.text_tracks[1].id),
    };

    let opened = MediaFileToOpen {
        last_playing: Some(LastPlaying {
            media_file_id,
            tracks: picked,
        }),
        ..pressed_play_on(media_file_id)
    };
    let moved = playback::get_playback(&db, &ada, opened).await.unwrap();

    assert_eq!(moved.starting_tracks, picked);
}

#[database_test]
async fn starts_with_the_audio_corrected_to_the_original_language(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let (movie, _, media_file_id) = create_movie(&db).await;
    sqlx::query!(
        "UPDATE contents SET original_language = 'ko' WHERE id = $1",
        movie as ContentId,
    )
    .execute(&db)
    .await
    .unwrap();
    // The French dub, which the file marks default, then Korean with a wrong code
    sqlx::query!("DELETE FROM audio_tracks")
        .execute(&db)
        .await
        .unwrap();
    support::create_tracks(&db, media_file_id, 1080, &["fr", "kr"], &[]).await;
    let before = open(&db, &ada, media_file_id).await;
    let [french, korean] = &before.audio_tracks[..] else {
        panic!("two Audio Tracks were saved");
    };
    assert_eq!(before.starting_tracks.audio_track_id, Some(french.id));

    media_files::correct_audio_track(&db, media_file_id, korean.id, Some("ko"))
        .await
        .unwrap();

    let after = open(&db, &ada, media_file_id).await;
    assert_eq!(after.starting_tracks.audio_track_id, Some(korean.id));
    let name = &after.audio_tracks[1].name;
    assert!(name.starts_with("Korean"), "{name}");
}

#[database_test]
async fn offers_the_subtitles_as_corrected(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let mut grace = support::create_user(&db, "grace").await;
    grace.preferences.prefers_sdh = true;
    let (_, _, media_file_id) = create_movie(&db).await;
    support::create_tracks(&db, media_file_id, 1080, &[], &["en", "en"]).await;
    let saved = media_files::get_video(&db, media_file_id).await.unwrap();
    let [first, second] = &saved.unwrap().text_tracks[..] else {
        panic!("two Text Tracks were saved");
    };
    let correct = async |track_id, is_forced, is_sdh| {
        let correction = TextTrackCorrection {
            language: Some("en".to_owned()),
            is_forced,
            is_sdh,
        };
        media_files::correct_text_track(&db, media_file_id, track_id, &correction)
            .await
            .unwrap();
    };
    let offered = async |user| {
        let playback = open(&db, user, media_file_id).await;
        playback
            .text_tracks
            .into_iter()
            .map(|track| (track.id, track.name))
            .collect::<Vec<_>>()
    };

    correct(second.id, false, true).await;

    let sdh = [(second.id, "English (SDH)".to_owned())];
    let regular = [(first.id, "English".to_owned())];
    assert_eq!(offered(&grace).await, sdh);
    assert_eq!(offered(&ada).await, regular);

    // A Forced Text Track leaves the menu, and shows while subtitles are off
    correct(first.id, true, false).await;

    assert_eq!(offered(&ada).await, sdh);
    let playback = open(&db, &ada, media_file_id).await;
    let forced = playback.audio_tracks[0].forced_text_track.as_ref();
    assert_eq!(forced.map(|track| track.id), Some(first.id));

    // It comes back once it's corrected again
    correct(first.id, false, false).await;

    assert_eq!(offered(&ada).await, regular);
}
