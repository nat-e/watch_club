//! The Activity Feed, through `domain::activity_feed`: what playing adds to it, the entries it goes
//! in, and its pages. Every video plays for 2 hours.

use std::time::Duration;

use futures_util::{FutureExt as _, StreamExt as _};
use sqlx::PgPool;
use watch_club::{
    AppContext,
    changes::Change,
    db::Pool,
    domain::{
        accounts::{
            preferences::Locale,
            users::{self, CurrentUser, UserId},
        },
        activity_feed::{self, FeedCursor, FeedEntry, FeedEntryId, FeedPage},
        contents::{ContentId, ContentType, MediaId, MediaNumbers, MediaType},
        library::media_files::MediaFileId,
        playback,
        watch_progress::{self, WatchedScope},
    },
};
use watch_club_test_macros::database_test;

use crate::support;

/// A Movie with one video.
struct Movie {
    content: ContentId,
    media: MediaId,
    video: MediaFileId,
}

async fn create_movie(db: &Pool, tmdb_id: &str) -> Movie {
    let content_id =
        support::create_content(db, ContentType::Movie, tmdb_id, "Example Movie", None).await;
    let media_id = support::add_to_library(db, content_id).await;
    Movie {
        content: content_id,
        media: media_id,
        video: support::media_file_of(db, media_id).await,
    }
}

async fn play_to_minute(
    context: &AppContext,
    user: &CurrentUser,
    media_file_id: MediaFileId,
    minute: u64,
) {
    let position = Duration::from_mins(minute);
    playback::record_position(context, user.id, media_file_id, position)
        .await
        .unwrap();
}

/// Plays the video past 90%, from its beginning.
async fn finish(context: &AppContext, user: &CurrentUser, media_file_id: MediaFileId) {
    play_to_minute(context, user, media_file_id, 5).await;
    play_to_minute(context, user, media_file_id, 110).await;
}

async fn first_page(db: &Pool) -> FeedPage {
    page_after(db, None).await
}

async fn page_after(db: &Pool, after: Option<FeedCursor>) -> FeedPage {
    activity_feed::list(db, after, Locale::EnUs).await.unwrap()
}

/// Returns the Contents of each entry of the first page, in order.
async fn contents_by_entry(db: &Pool) -> Vec<Vec<ContentId>> {
    let page = first_page(db).await;
    page.entries.iter().map(content_ids).collect()
}

fn content_ids(entry: &FeedEntry) -> Vec<ContentId> {
    entry.contents.iter().map(|content| content.id).collect()
}

fn entry_ids(page: &FeedPage) -> Vec<FeedEntryId> {
    page.entries.iter().map(|entry| entry.id).collect()
}

/// Makes the entries start that many hours earlier. Their latest events stay as recent.
async fn age_starts(db: &Pool, hours: i32) {
    sqlx::query!(
        "UPDATE feed_entries SET started_at = started_at - make_interval(hours => $1)",
        hours,
    )
    .execute(db)
    .await
    .unwrap();
}

/// Adds an entry of the User at this time, such as `2026-12-01T20:00:00Z`, with this Media.
async fn insert_entry(db: &Pool, user: &CurrentUser, time: &str, media_id: MediaId) -> FeedEntryId {
    sqlx::query_scalar!(
        r#"
        WITH entry AS (
            INSERT INTO feed_entries (user_id, started_at, latest_at)
            VALUES ($1, $2::text::timestamptz, $2::text::timestamptz)
            RETURNING id
        )
        INSERT INTO feed_events (feed_entry_id, media_id)
        SELECT id, $3
        FROM entry
        RETURNING feed_entry_id
        "#,
        user.id as UserId,
        time,
        media_id as MediaId,
    )
    .fetch_one(db)
    .await
    .unwrap()
}

mod finishing {
    use super::*;

    #[database_test]
    async fn adds_one_event_and_tells_everyone(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let context = support::app_context(&db).await;
        let ada = support::create_user(&db, "ada").await;
        let grace = support::create_user(&db, "grace").await;
        let movie = create_movie(&db, "9000001").await;
        let mut graces_changes = Box::pin(context.changes.subscribe(&grace));

        play_to_minute(&context, &ada, movie.video, 107).await;
        let before = first_page(&db).await;
        let told_before = graces_changes.next().now_or_never();
        play_to_minute(&context, &ada, movie.video, 108).await;
        let once_finished = first_page(&db).await;
        let told_once_finished = graces_changes.next().now_or_never();
        // The end credits
        play_to_minute(&context, &ada, movie.video, 109).await;
        play_to_minute(&context, &ada, movie.video, 120).await;

        assert_eq!(before.entries, []);
        assert_eq!(told_before, None);
        assert_eq!(once_finished.entries.len(), 1);
        assert_eq!(once_finished.entries[0].user.id, ada.id);
        assert_eq!(content_ids(&once_finished.entries[0]), [movie.content]);
        assert_eq!(told_once_finished, Some(Some(Change::ActivityFeed)));
        assert_eq!(first_page(&db).await, once_finished);
        assert_eq!(graces_changes.next().now_or_never(), None);
    }

    #[database_test]
    async fn counts_a_first_position_past_90_percent(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let context = support::app_context(&db).await;
        let ada = support::create_user(&db, "ada").await;
        let movie = create_movie(&db, "9000001").await;

        play_to_minute(&context, &ada, movie.video, 119).await;

        assert_eq!(contents_by_entry(&db).await, [[movie.content]]);
    }

    #[database_test]
    async fn adds_both_episodes_of_a_file_in_watching_order(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let context = support::app_context(&db).await;
        let ada = support::create_user(&db, "ada").await;
        let tv_show =
            support::create_content(&db, ContentType::TvShow, "9000002", "Example Show", None)
                .await;
        // The second one was saved first
        let episodes = support::add_episodes(&db, tv_show, &[(1, 2, "Two"), (1, 1, "One")]).await;
        let source_id = support::create_filesystem_source(&db, MediaType::TvShowEpisode).await;
        let media_file_id =
            support::create_media_file(&db, source_id, "Example Show S01E01E02.mkv").await;
        for episode in episodes {
            support::hold_part(&db, media_file_id, episode, 1).await;
        }

        finish(&context, &ada, media_file_id).await;

        let page = first_page(&db).await;
        assert_eq!(page.entries.len(), 1);
        assert_eq!(page.entries[0].contents.len(), 1);
        assert_eq!(page.entries[0].content_count, 1);
        let numbers = [1, 2].map(|number| MediaNumbers {
            group_number: Some(1),
            number_in_group: Some(number),
        });
        assert_eq!(page.entries[0].contents[0].media, numbers);
    }

    #[database_test]
    async fn isnt_what_marking_does(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let context = support::app_context(&db).await;
        let ada = support::create_user(&db, "ada").await;
        let marked = create_movie(&db, "9000001").await;
        let played = create_movie(&db, "9000006").await;
        let mark = async |content_id, is_watched| {
            watch_progress::mark(&context, ada.id, content_id, WatchedScope::All, is_watched)
                .await
                .unwrap();
        };

        mark(marked.content, true).await;
        let once_marked = contents_by_entry(&db).await;
        finish(&context, &ada, played.video).await;
        mark(played.content, false).await;

        assert_eq!(once_marked, Vec::<Vec<ContentId>>::new());
        assert_eq!(contents_by_entry(&db).await, [[played.content]]);
    }

    #[database_test]
    async fn saves_no_position_when_its_event_cant_be(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let context = support::app_context(&db).await;
        let ada = support::create_user(&db, "ada").await;
        let movie = create_movie(&db, "9000001").await;
        play_to_minute(&context, &ada, movie.video, 60).await;
        sqlx::raw_sql(
            r"
            CREATE FUNCTION fail() RETURNS trigger LANGUAGE plpgsql
                AS $$ BEGIN RAISE EXCEPTION 'the test fails it'; END $$;
            CREATE TRIGGER fail BEFORE INSERT ON feed_entries EXECUTE FUNCTION fail();
            ",
        )
        .execute(&db)
        .await
        .unwrap();

        let position = Duration::from_mins(110);
        let refused = playback::record_position(&context, ada.id, movie.video, position).await;
        let progress = watch_progress::progress_by_media(&db, ada.id, movie.content)
            .await
            .unwrap();
        sqlx::raw_sql("DROP TRIGGER fail ON feed_entries")
            .execute(&db)
            .await
            .unwrap();
        play_to_minute(&context, &ada, movie.video, 110).await;

        assert!(refused.is_err(), "{refused:?}");
        assert!(!progress[&movie.media].is_watched);
        assert_eq!(progress[&movie.media].percent, Some(50));
        // The next position still finishes it
        assert_eq!(contents_by_entry(&db).await, [[movie.content]]);
    }
}

mod entries {
    use super::*;

    #[database_test]
    async fn take_in_what_their_user_finishes_for_12_hours(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let context = support::app_context(&db).await;
        let ada = support::create_user(&db, "ada").await;
        let grace = support::create_user(&db, "grace").await;
        let first = create_movie(&db, "9000001").await;
        let second = create_movie(&db, "9000006").await;
        let third = create_movie(&db, "9000007").await;

        finish(&context, &ada, first.video).await;
        finish(&context, &grace, first.video).await;
        let one_each = first_page(&db).await;
        age_starts(&db, 11).await;
        finish(&context, &ada, second.video).await;
        let within_12_hours = first_page(&db).await;
        // Its last event is recent, but it started 12 hours ago
        age_starts(&db, 1).await;
        finish(&context, &ada, third.video).await;
        let after_12_hours = first_page(&db).await;

        assert_eq!(one_each.entries.len(), 2);
        assert_eq!(one_each.entries[0].user.id, grace.id);
        // Ada's moved to the top, and has both, the last finished first
        assert_eq!(within_12_hours.entries.len(), 2);
        assert_eq!(within_12_hours.entries[0].id, one_each.entries[1].id);
        assert!(within_12_hours.entries[0].latest_at > one_each.entries[1].latest_at);
        assert_eq!(
            content_ids(&within_12_hours.entries[0]),
            [second.content, first.content]
        );
        assert_eq!(after_12_hours.entries.len(), 3);
        assert_eq!(content_ids(&after_12_hours.entries[0]), [third.content]);
    }

    #[database_test]
    async fn hold_a_replay_once_until_12_hours_later(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let context = support::app_context(&db).await;
        let ada = support::create_user(&db, "ada").await;
        let movie = create_movie(&db, "9000001").await;
        finish(&context, &ada, movie.video).await;
        let once_finished = first_page(&db).await;
        let mut changes = Box::pin(context.changes.subscribe(&ada));

        finish(&context, &ada, movie.video).await;
        let replayed = first_page(&db).await;
        while let Some(change) = changes.next().now_or_never().flatten() {
            assert_ne!(change, Change::ActivityFeed);
        }
        age_starts(&db, 12).await;
        finish(&context, &ada, movie.video).await;

        assert_eq!(replayed, once_finished);
        assert_eq!(
            contents_by_entry(&db).await,
            [[movie.content], [movie.content]]
        );
    }

    #[database_test]
    async fn show_their_4_last_contents_and_count_them_all(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let context = support::app_context(&db).await;
        let ada = support::create_user(&db, "ada").await;
        let mut finished = Vec::new();
        for number in 1..=6 {
            let movie = create_movie(&db, &format!("900000{number}")).await;
            finish(&context, &ada, movie.video).await;
            finished.push(movie.content);
        }

        let by_time = first_page(&db).await;
        // At the same time, the last Content by ID comes first
        sqlx::query!("UPDATE feed_events SET inserted_at = now()")
            .execute(&db)
            .await
            .unwrap();
        let by_id = first_page(&db).await;

        finished.reverse();
        for page in [by_time, by_id] {
            assert_eq!(content_ids(&page.entries[0]), finished[..4]);
            assert_eq!(page.entries[0].content_count, 6);
        }
    }

    #[database_test]
    async fn go_with_their_user_and_hide_without_their_media(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let context = support::app_context(&db).await;
        let ada = support::create_user(&db, "ada").await;
        let grace = support::create_user(&db, "grace").await;
        let first = create_movie(&db, "9000001").await;
        let second = create_movie(&db, "9000006").await;
        finish(&context, &ada, first.video).await;
        finish(&context, &grace, second.video).await;

        users::delete(&context, grace.id).await.unwrap();
        let once_deleted = contents_by_entry(&db).await;
        let entry_count = sqlx::query_scalar!("SELECT count(*) FROM feed_entries")
            .fetch_one(&db)
            .await
            .unwrap();
        sqlx::query!("DELETE FROM media WHERE id = $1", first.media as MediaId)
            .execute(&db)
            .await
            .unwrap();

        assert_eq!(once_deleted, [[first.content]]);
        assert_eq!(entry_count, Some(1));
        assert_eq!(first_page(&db).await.entries, []);
    }
}

mod pages {
    use super::*;

    #[database_test]
    async fn follow_each_other_also_between_entries_of_the_same_time(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let movie = create_movie(&db, "9000001").await;
        let mut entries = Vec::new();
        for index in 0..20 {
            // Entries 5 to 14 are at the same time, across the ends of both first pages
            let day = match index {
                0..5 => index + 1,
                5..15 => 10,
                _ => index,
            };
            let time = format!("2026-11-{day:02}T20:00:00.123456Z");
            entries.push(insert_entry(&db, &ada, &time, movie.media).await);
        }
        entries.reverse();

        let first = first_page(&db).await;
        let second = page_after(&db, first.next_after).await;
        let third = page_after(&db, second.next_after).await;

        assert_eq!(entry_ids(&first), entries[..8]);
        assert_eq!(entry_ids(&second), entries[8..16]);
        assert_eq!(entry_ids(&third), entries[16..]);
        assert_eq!(third.next_after, None);
    }

    #[database_test]
    async fn end_with_the_last_full_one(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let movie = create_movie(&db, "9000001").await;
        for _ in 0..8 {
            insert_entry(&db, &ada, "2026-11-01T20:00:00Z", movie.media).await;
        }

        let page = first_page(&db).await;

        assert_eq!(page.entries.len(), 8);
        assert_eq!(page.next_after, None);
    }

    #[database_test]
    async fn go_on_when_the_last_entry_moves_up_or_goes_away(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let grace = support::create_user(&db, "grace").await;
        let movie = create_movie(&db, "9000001").await;
        let mut entries = Vec::new();
        for day in 1..=17 {
            let time = format!("2026-11-{day:02}T20:00:00Z");
            // Grace's is the last of the first page
            let user = if day == 10 { &grace } else { &ada };
            entries.push(insert_entry(&db, user, &time, movie.media).await);
        }
        entries.reverse();
        let first = first_page(&db).await;

        sqlx::query!(
            "UPDATE feed_entries SET latest_at = now() WHERE id = $1",
            entries[7] as FeedEntryId
        )
        .execute(&db)
        .await
        .unwrap();
        let once_moved_up = page_after(&db, first.next_after).await;
        users::delete(&support::app_context(&db).await, grace.id)
            .await
            .unwrap();
        let once_deleted = page_after(&db, first.next_after).await;

        assert_eq!(entry_ids(&first), entries[..8]);
        assert_eq!(entry_ids(&once_moved_up), entries[8..16]);
        assert_eq!(once_deleted, once_moved_up);
    }

    #[database_test]
    async fn skip_the_entries_without_events(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let kept = create_movie(&db, "9000001").await;
        let deleted = create_movie(&db, "9000006").await;
        let mut entries = Vec::new();
        for day in 1..=18 {
            let time = format!("2026-11-{day:02}T20:00:00Z");
            let movie = if day % 2 == 0 { &kept } else { &deleted };
            let entry_id = insert_entry(&db, &ada, &time, movie.media).await;
            if day % 2 == 0 {
                entries.push(entry_id);
            }
        }
        entries.reverse();
        sqlx::query!("DELETE FROM media WHERE id = $1", deleted.media as MediaId)
            .execute(&db)
            .await
            .unwrap();

        let first = first_page(&db).await;
        let second = page_after(&db, first.next_after).await;

        assert_eq!(entry_ids(&first), entries[..8]);
        assert_eq!(entry_ids(&second), entries[8..]);
        assert_eq!(second.next_after, None);
    }

    #[database_test]
    async fn end_empty_past_the_oldest_entry(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let movie = create_movie(&db, "9000001").await;
        for day in 1..=9 {
            let time = format!("2026-11-{day:02}T20:00:00Z");
            insert_entry(&db, &ada, &time, movie.media).await;
        }
        let first = first_page(&db).await;
        // Everything after the first page goes away
        sqlx::query!("DELETE FROM feed_entries WHERE latest_at < '2026-11-02'")
            .execute(&db)
            .await
            .unwrap();

        let second = page_after(&db, first.next_after).await;

        assert_eq!(
            second,
            FeedPage {
                entries: Vec::new(),
                next_after: None,
            }
        );
    }
}
