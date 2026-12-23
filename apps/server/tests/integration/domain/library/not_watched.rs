//! Browse's Not watched filter: what it hides for the User, and what comes back.

use std::time::Duration;

use sqlx::PgPool;
use watch_club::{
    db::Pool,
    domain::{
        accounts::users::CurrentUser,
        contents::{ContentId, ContentType, Genre, MediaId, MediaType},
        library::{BrowseQuery, LibrarySort},
        playback,
        watch_progress::{self, WatchedScope},
    },
};
use watch_club_test_macros::database_test;

use super::{Facts, NO_FACTS, add, add_movie, page, query, titles, titles_of};
use crate::support;

/// Returns Browse's query of what the User hasn't Watched of the Content Type, from A to Z.
fn not_watched_by(user: &CurrentUser, content_type: ContentType) -> BrowseQuery {
    BrowseQuery {
        not_watched_by: Some(user.id),
        ..query(content_type, LibrarySort::Title)
    }
}

/// Marks what the scope names in the Content as watched by the User.
async fn mark_watched(db: &Pool, user: &CurrentUser, content_id: ContentId, scope: WatchedScope) {
    let context = support::app_context(db).await;
    watch_progress::mark(&context, user.id, content_id, scope, true)
        .await
        .unwrap();
}

/// Plays half of the Movie, from a new video of it.
async fn play_half(db: &Pool, user: &CurrentUser, movie: ContentId) {
    let media_id = support::media_ids(db, movie).await[0];
    let source_id = support::create_filesystem_source(db, MediaType::Movie).await;
    let media_file_id = support::create_media_file(db, source_id, "example.mkv").await;
    support::hold_part(db, media_file_id, media_id, 1).await;

    let context = support::app_context(db).await;
    // Every video plays for 2 hours
    playback::record_position(&context, user.id, media_file_id, Duration::from_hours(1))
        .await
        .unwrap();
}

/// Saves a TV Show in the Library with a season of released Episodes, and returns them.
async fn add_tv_show(db: &Pool, episode_count: i32) -> (ContentId, Vec<MediaId>) {
    let tv_show =
        support::create_content(db, ContentType::TvShow, "9000104", "Example Show", None).await;
    let episodes = support::add_released_season(db, tv_show, episode_count).await;
    support::add_to_library(db, tv_show).await;
    (tv_show, episodes)
}

#[database_test]
async fn hides_the_movies_the_user_finished(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let adelie = add_movie(&db, 1, "Adélie", NO_FACTS).await;
    let brambles = add_movie(&db, 2, "Brambles", NO_FACTS).await;
    add_movie(&db, 3, "Corvée", NO_FACTS).await;

    mark_watched(&db, &ada, adelie, WatchedScope::All).await;
    play_half(&db, &ada, brambles).await;

    let for_ada = titles(&db, &not_watched_by(&ada, ContentType::Movie)).await;
    let for_grace = titles(&db, &not_watched_by(&grace, ContentType::Movie)).await;
    assert_eq!(for_ada, ["Brambles", "Corvée"]);
    assert_eq!(for_grace, ["Adélie", "Brambles", "Corvée"]);
}

#[database_test]
async fn hides_a_watched_movie_while_the_user_plays_it_again(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let adelie = add_movie(&db, 1, "Adélie", NO_FACTS).await;

    mark_watched(&db, &ada, adelie, WatchedScope::All).await;
    play_half(&db, &ada, adelie).await;

    let not_watched = titles(&db, &not_watched_by(&ada, ContentType::Movie)).await;
    assert_eq!(not_watched, Vec::<String>::new());
}

#[database_test]
async fn hides_a_tv_show_from_its_last_released_episode_to_the_next(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let (tv_show, episodes) = add_tv_show(&db, 3).await;
    support::set_release_date(&db, episodes[2], "2999-01-01").await;
    let not_watched = not_watched_by(&ada, ContentType::TvShow);

    let first = WatchedScope::Media {
        media_id: episodes[0],
    };
    mark_watched(&db, &ada, tv_show, first).await;
    let in_progress = titles(&db, &not_watched).await;

    mark_watched(&db, &ada, tv_show, WatchedScope::All).await;
    let finished = titles(&db, &not_watched).await;

    support::set_release_date(&db, episodes[2], "2017-03-14").await;
    let with_a_new_episode = titles(&db, &not_watched).await;

    assert_eq!(in_progress, ["Example Show"]);
    assert_eq!(finished, Vec::<String>::new());
    assert_eq!(with_a_new_episode, ["Example Show"]);
}

#[database_test]
async fn keeps_a_tv_show_without_a_released_episode(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let (tv_show, episodes) = add_tv_show(&db, 1).await;
    support::set_release_date(&db, episodes[0], "2999-01-01").await;

    mark_watched(&db, &ada, tv_show, WatchedScope::All).await;

    let not_watched = titles(&db, &not_watched_by(&ada, ContentType::TvShow)).await;
    assert_eq!(not_watched, ["Example Show"]);
}

#[database_test]
async fn hides_the_books_the_user_read(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let sandglass = add(&db, ContentType::Book, 1, "Sandglass", NO_FACTS).await;
    add(&db, ContentType::Book, 2, "Tidewater", NO_FACTS).await;

    mark_watched(&db, &ada, sandglass, WatchedScope::All).await;

    let not_read = titles(&db, &not_watched_by(&ada, ContentType::Book)).await;
    assert_eq!(not_read, ["Tidewater"]);
}

#[database_test]
async fn combines_with_the_other_filters(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let drama = Facts {
        genres: &[Genre::Drama],
        ..NO_FACTS
    };
    let adelie = add_movie(&db, 1, "Adélie", drama).await;
    add_movie(&db, 2, "Brambles", drama).await;
    add_movie(&db, 3, "Corvée", NO_FACTS).await;

    mark_watched(&db, &ada, adelie, WatchedScope::All).await;

    let not_watched_dramas = BrowseQuery {
        genres: vec![Genre::Drama],
        ..not_watched_by(&ada, ContentType::Movie)
    };
    assert_eq!(titles(&db, &not_watched_dramas).await, ["Brambles"]);
}

#[database_test]
async fn goes_on_after_a_page_whose_contents_were_watched_meanwhile(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let mut movies = Vec::new();
    for number in 1..=43 {
        movies.push(add_movie(&db, number, &format!("Movie {number:02}"), NO_FACTS).await);
    }
    mark_watched(&db, &ada, movies[0], WatchedScope::All).await;
    let not_watched = not_watched_by(&ada, ContentType::Movie);

    let first_page = page(&db, &not_watched, None).await;
    // The first and the last of the page
    mark_watched(&db, &ada, movies[1], WatchedScope::All).await;
    mark_watched(&db, &ada, movies[40], WatchedScope::All).await;
    let second_page = page(&db, &not_watched, first_page.next_after).await;

    assert_eq!(first_page.contents.len(), 40);
    assert_eq!(first_page.next_after, Some(movies[40]));
    assert_eq!(titles_of(&second_page), ["Movie 42", "Movie 43"]);
    assert_eq!(second_page.next_after, None);
}
