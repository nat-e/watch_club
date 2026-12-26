//! Watch Progress, through `domain::watch_progress`: marking a Content as watched or not, and what
//! its User watches next. Every video plays for 2 hours.

use std::time::Duration;

use futures_util::{FutureExt as _, StreamExt as _};
use jiff::{Timestamp, ToSpan as _, tz::TimeZone};
use sqlx::PgPool;
use watch_club::{
    AppContext,
    changes::Change,
    db::Pool,
    domain::{
        accounts::users::CurrentUser,
        contents::{ContentId, ContentType, MediaId, MediaType},
        library::media_files::MediaFileId,
        playback,
        watch_progress::{
            self, ContentWatchProgress, MarkError, NextMedia, WatchStatus, WatchedScope,
        },
    },
};
use watch_club_test_macros::database_test;

use crate::support;

mod continue_watching;
mod watchers;

/// Saves Cinder Cove, a TV Show without Episodes, and returns its ID.
async fn create_cinder_cove(db: &Pool) -> ContentId {
    support::create_content(db, ContentType::TvShow, "9000002", "Cinder Cove", None).await
}

/// Returns the User's progress in the Content.
async fn progress(db: &Pool, user: &CurrentUser, content_id: ContentId) -> ContentWatchProgress {
    watch_progress::progress_by_content(db, user.id, &[content_id])
        .await
        .unwrap()
        .remove(&content_id)
        .unwrap()
}

/// Returns the Media the User watches next in the Content.
async fn next_media(db: &Pool, user: &CurrentUser, content_id: ContentId) -> NextMedia {
    progress(db, user, content_id).await.next_media.unwrap()
}

/// Returns the Media of the Content that the User watched, in watching order.
async fn watched_media(db: &Pool, user: &CurrentUser, content_id: ContentId) -> Vec<MediaId> {
    let progress_by_media = watch_progress::progress_by_media(db, user.id, content_id)
        .await
        .unwrap();
    let mut media_ids = support::media_ids(db, content_id).await;
    media_ids.retain(|media_id| {
        progress_by_media
            .get(media_id)
            .is_some_and(|progress| progress.is_watched)
    });
    media_ids
}

/// Marks what the scope names in the Content as watched by the User, or as not watched.
async fn mark(
    db: &Pool,
    user: &CurrentUser,
    content_id: ContentId,
    scope: WatchedScope,
    is_watched: bool,
) {
    let context = support::app_context(db).await;
    watch_progress::mark(&context, user.id, content_id, scope, is_watched)
        .await
        .unwrap();
}

/// Adds that many seasons of two released Episodes to the TV Show, and returns the Episodes, in
/// watching order.
async fn add_seasons(db: &Pool, tv_show: ContentId, season_count: i32) -> Vec<MediaId> {
    let numbers: Vec<_> = (1..=season_count)
        .flat_map(|season| [(season, 1, "Arrival"), (season, 2, "Departure")])
        .collect();
    let episodes = support::add_episodes(db, tv_show, &numbers).await;
    for &episode in &episodes {
        support::set_release_date(db, episode, "2017-03-07").await;
    }
    episodes
}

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

/// Returns the day that many days from today in UTC, such as `2026-12-23`.
fn days_from_today(days: i32) -> String {
    let today = Timestamp::now().to_zoned(TimeZone::UTC).date();
    today.checked_add(days.days()).unwrap().to_string()
}

mod mark {
    use super::*;

    #[database_test]
    async fn marks_a_movie_as_watched_for_its_user_only_then_as_not_watched(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let grace = support::create_user(&db, "grace").await;
        let adelie =
            support::create_content(&db, ContentType::Movie, "9000001", "Adélie", None).await;

        mark(&db, &ada, adelie, WatchedScope::All, true).await;
        let for_ada = progress(&db, &ada, adelie).await.status;
        let for_grace = progress(&db, &grace, adelie).await.status;
        mark(&db, &ada, adelie, WatchedScope::All, false).await;
        let once_unmarked = progress(&db, &ada, adelie).await.status;

        assert_eq!(for_ada, WatchStatus::Watched);
        assert_eq!(for_grace, WatchStatus::NotStarted);
        assert_eq!(once_unmarked, WatchStatus::NotStarted);
    }

    #[database_test]
    async fn marks_a_movie_that_comes_out_later(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let adelie =
            support::create_content(&db, ContentType::Movie, "9000001", "Adélie", None).await;
        let media_id = support::media_ids(&db, adelie).await[0];
        support::set_release_date(&db, media_id, &days_from_today(1)).await;

        mark(&db, &ada, adelie, WatchedScope::Media { media_id }, true).await;

        assert_eq!(
            progress(&db, &ada, adelie).await.status,
            WatchStatus::Watched
        );
    }

    #[database_test]
    async fn leaves_out_the_episodes_that_arent_released(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let cinder_cove = create_cinder_cove(&db).await;
        let episodes = support::add_released_season(&db, cinder_cove, 4).await;
        support::set_release_date(&db, episodes[1], &days_from_today(0)).await;
        support::set_release_date(&db, episodes[2], &days_from_today(1)).await;
        sqlx::query!(
            "UPDATE media SET release_date = NULL WHERE id = $1",
            episodes[3] as MediaId
        )
        .execute(&db)
        .await
        .unwrap();

        for scope in [
            WatchedScope::All,
            WatchedScope::Group { group_number: 1 },
            WatchedScope::Media {
                media_id: episodes[2],
            },
        ] {
            mark(&db, &ada, cinder_cove, scope, true).await;
        }

        assert_eq!(watched_media(&db, &ada, cinder_cove).await, episodes[..2]);
        assert_eq!(
            progress(&db, &ada, cinder_cove).await.status,
            WatchStatus::Watched
        );

        // Then the next one comes out
        support::set_release_date(&db, episodes[2], &days_from_today(0)).await;
        assert_eq!(
            progress(&db, &ada, cinder_cove).await.status,
            WatchStatus::InProgress
        );
    }

    #[database_test]
    async fn marks_one_season(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let tv_show = create_cinder_cove(&db).await;
        let first_season = support::add_released_season(&db, tv_show, 2).await;
        let second_season = support::add_episodes(&db, tv_show, &[(2, 1, "Next")]).await;
        support::set_release_date(&db, second_season[0], "2018-03-07").await;
        let scope = WatchedScope::Group { group_number: 1 };

        mark(&db, &ada, tv_show, scope, true).await;
        let once_marked = watched_media(&db, &ada, tv_show).await;
        let status = progress(&db, &ada, tv_show).await.status;
        mark(&db, &ada, tv_show, scope, false).await;

        assert_eq!(once_marked, first_season);
        assert_eq!(status, WatchStatus::InProgress);
        assert_eq!(watched_media(&db, &ada, tv_show).await, []);
    }

    #[database_test]
    async fn clears_every_episode_even_one_no_longer_released(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let cinder_cove = create_cinder_cove(&db).await;
        let episodes = support::add_released_season(&db, cinder_cove, 2).await;
        mark(&db, &ada, cinder_cove, WatchedScope::All, true).await;
        // A refresh can move a release date
        support::set_release_date(&db, episodes[1], &days_from_today(7)).await;

        mark(&db, &ada, cinder_cove, WatchedScope::All, false).await;

        assert_eq!(watched_media(&db, &ada, cinder_cove).await, []);
    }

    #[database_test]
    async fn never_watches_a_tv_show_without_a_released_episode(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let cinder_cove = create_cinder_cove(&db).await;
        let without_episodes = progress(&db, &ada, cinder_cove).await;
        let episodes = support::add_episodes(&db, cinder_cove, &[(1, 1, "2:34:56")]).await;

        mark(&db, &ada, cinder_cove, WatchedScope::All, true).await;
        let with_an_unreleased_episode = progress(&db, &ada, cinder_cove).await;
        support::set_release_date(&db, episodes[0], &days_from_today(0)).await;
        let once_released = progress(&db, &ada, cinder_cove).await;

        assert_eq!(
            without_episodes,
            ContentWatchProgress {
                status: WatchStatus::NotStarted,
                next_media: None,
                percent: None,
                can_mark_watched: false,
            }
        );
        assert_eq!(with_an_unreleased_episode.status, WatchStatus::NotStarted);
        assert!(!with_an_unreleased_episode.can_mark_watched);
        assert_eq!(once_released.status, WatchStatus::NotStarted);
        assert!(once_released.can_mark_watched);
    }

    #[database_test]
    async fn refuses_what_the_content_doesnt_have(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let context = support::app_context(&db).await;
        let ada = support::create_user(&db, "ada").await;
        let cinder_cove = create_cinder_cove(&db).await;
        // Out later, so that nothing would change if it was found
        let episodes = support::add_episodes(&db, cinder_cove, &[(1, 1, "2:34:56")]).await;
        let adelie =
            support::create_content(&db, ContentType::Movie, "9000001", "Adélie", None).await;
        let mut changes = Box::pin(context.changes.subscribe(&ada));

        for (content_id, scope) in [
            (cinder_cove, WatchedScope::Group { group_number: 2 }),
            (adelie, WatchedScope::Group { group_number: 1 }),
            (
                adelie,
                WatchedScope::Media {
                    media_id: episodes[0],
                },
            ),
        ] {
            for is_watched in [true, false] {
                let result =
                    watch_progress::mark(&context, ada.id, content_id, scope, is_watched).await;
                assert!(matches!(result, Err(MarkError::NotFound)), "{scope:?}");
            }
        }

        assert_eq!(watched_media(&db, &ada, adelie).await, []);
        assert_eq!(watched_media(&db, &ada, cinder_cove).await, []);
        assert_eq!(changes.next().now_or_never(), None);
    }

    #[database_test]
    async fn tells_the_users_apps_and_nobody_elses(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let context = support::app_context(&db).await;
        let ada = support::create_user(&db, "ada").await;
        let grace = support::create_user(&db, "grace").await;
        let adelie =
            support::create_content(&db, ContentType::Movie, "9000001", "Adélie", None).await;
        let mut adas_changes = Box::pin(context.changes.subscribe(&ada));
        let mut graces_changes = Box::pin(context.changes.subscribe(&grace));

        for is_watched in [true, false] {
            watch_progress::mark(&context, ada.id, adelie, WatchedScope::All, is_watched)
                .await
                .unwrap();
        }

        let change = Change::WatchProgress { content_id: adelie };
        assert_eq!(adas_changes.next().await, Some(change));
        assert_eq!(adas_changes.next().await, Some(change));
        assert_eq!(graces_changes.next().now_or_never(), None);
    }
}

mod next_media {
    use super::*;

    #[database_test]
    async fn is_the_episode_after_the_last_marked_even_when_its_missing(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let cinder_cove = create_cinder_cove(&db).await;
        let episodes = support::add_released_season(&db, cinder_cove, 5).await;
        // All but Episode 4
        for index in [0, 1, 2, 4] {
            support::add_media_to_library(&db, episodes[index]).await;
        }
        let episode = |index: usize| WatchedScope::Media {
            media_id: episodes[index],
        };

        mark(&db, &ada, cinder_cove, episode(2), true).await;
        let missing = next_media(&db, &ada, cinder_cove).await;
        support::add_media_to_library(&db, episodes[3]).await;
        let arrived = next_media(&db, &ada, cinder_cove).await;
        mark(&db, &ada, cinder_cove, episode(3), true).await;
        let after_marking_it = next_media(&db, &ada, cinder_cove).await;
        mark(&db, &ada, cinder_cove, episode(4), true).await;
        let after_the_last = next_media(&db, &ada, cinder_cove).await;

        assert_eq!(
            missing,
            NextMedia {
                id: episodes[3],
                group_number: Some(1),
                number_in_group: Some(4),
                is_in_library: false,
                can_resume: false,
            }
        );
        assert_eq!(
            arrived,
            NextMedia {
                is_in_library: true,
                ..missing
            }
        );
        assert_eq!(after_marking_it.id, episodes[4]);
        assert_eq!(after_the_last.id, episodes[0]);
    }

    #[database_test]
    async fn starts_with_the_first_episode_and_ends_with_the_specials(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let cinder_cove = create_cinder_cove(&db).await;
        let episodes = support::add_released_season(&db, cinder_cove, 2).await;
        let specials = support::add_episodes(&db, cinder_cove, &[(0, 1, "The Making Of")]).await;
        support::set_release_date(&db, specials[0], "2017-03-07").await;
        // Only the last ones, which don't change where to start
        support::add_media_to_library(&db, episodes[1]).await;
        support::add_media_to_library(&db, specials[0]).await;

        let first = next_media(&db, &ada, cinder_cove).await;
        // Marks both at the same time, whatever was marked before
        mark(
            &db,
            &ada,
            cinder_cove,
            WatchedScope::Media {
                media_id: episodes[1],
            },
            true,
        )
        .await;
        mark(
            &db,
            &ada,
            cinder_cove,
            WatchedScope::Group { group_number: 1 },
            true,
        )
        .await;
        let after_the_season = next_media(&db, &ada, cinder_cove).await;

        assert_eq!(first.id, episodes[0]);
        assert!(!first.is_in_library);
        assert_eq!(after_the_season.id, specials[0]);
    }

    #[database_test]
    async fn leaves_out_an_unreleased_episode_unless_its_in_the_library(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let cinder_cove = create_cinder_cove(&db).await;
        let episodes = support::add_released_season(&db, cinder_cove, 2).await;
        support::set_release_date(&db, episodes[1], &days_from_today(7)).await;
        mark(&db, &ada, cinder_cove, WatchedScope::All, true).await;

        let unreleased = next_media(&db, &ada, cinder_cove).await;
        support::add_media_to_library(&db, episodes[1]).await;
        let in_library = next_media(&db, &ada, cinder_cove).await;

        assert_eq!(unreleased.id, episodes[0]);
        assert_eq!(in_library.id, episodes[1]);
    }

    #[database_test]
    async fn is_the_first_episode_not_watched_when_none_follows_the_last_watched(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let cinder_cove = create_cinder_cove(&db).await;
        let episodes = add_seasons(&db, cinder_cove, 3).await;
        mark(&db, &ada, cinder_cove, WatchedScope::All, true).await;

        let all_watched = next_media(&db, &ada, cinder_cove).await;
        let second_season = WatchedScope::Group { group_number: 2 };
        mark(&db, &ada, cinder_cove, second_season, false).await;
        let without_the_second_season = next_media(&db, &ada, cinder_cove).await;

        assert_eq!(all_watched.id, episodes[0]);
        assert_eq!(without_the_second_season.id, episodes[2]);
    }

    #[database_test]
    async fn follows_a_rewatch_whatever_isnt_watched_later(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let cinder_cove = create_cinder_cove(&db).await;
        let episodes = add_seasons(&db, cinder_cove, 2).await;
        let first_season = WatchedScope::Group { group_number: 1 };
        mark(&db, &ada, cinder_cove, first_season, true).await;

        let first_episode = WatchedScope::Media {
            media_id: episodes[0],
        };
        mark(&db, &ada, cinder_cove, first_episode, true).await;

        let next_media = next_media(&db, &ada, cinder_cove).await;
        assert_eq!(next_media.id, episodes[1]);
    }

    #[database_test]
    async fn is_the_first_episode_before_any_is_started_even_unreleased(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let cinder_cove = create_cinder_cove(&db).await;
        let episodes = support::add_released_season(&db, cinder_cove, 2).await;
        support::set_release_date(&db, episodes[0], &days_from_today(7)).await;

        let next_media = next_media(&db, &ada, cinder_cove).await;

        assert_eq!(next_media.id, episodes[0]);
    }

    #[database_test]
    async fn is_a_books_ebook_which_has_no_position(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let book =
            support::create_content(&db, ContentType::Book, "28722", "Frankenstein", None).await;
        let ebook = support::add_to_library(&db, book).await;

        mark(&db, &ada, book, WatchedScope::All, true).await;

        assert_eq!(
            progress(&db, &ada, book).await,
            ContentWatchProgress {
                status: WatchStatus::Watched,
                next_media: Some(NextMedia {
                    id: ebook,
                    group_number: None,
                    number_in_group: None,
                    is_in_library: true,
                    can_resume: false,
                }),
                percent: None,
                can_mark_watched: true,
            }
        );
    }

    #[database_test]
    async fn stays_a_movies_own_media_once_watched(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let adelie =
            support::create_content(&db, ContentType::Movie, "9000001", "Adélie", None).await;
        let media_id = support::add_to_library(&db, adelie).await;

        mark(&db, &ada, adelie, WatchedScope::All, true).await;

        let next_media = next_media(&db, &ada, adelie).await;
        assert_eq!(next_media.id, media_id);
        assert!(next_media.is_in_library);
    }
}
