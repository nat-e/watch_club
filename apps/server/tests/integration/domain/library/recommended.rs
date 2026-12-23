//! Browse's Recommended by friends filter: whose recommendations it keeps for the User.

use sqlx::PgPool;
use watch_club::{
    db::Pool,
    domain::{
        accounts::users::{self, CurrentUser},
        contents::{ContentId, ContentType},
        conversations::{self, MessageText},
        library::{BrowseQuery, LibrarySort},
        watch_progress::{self, WatchedScope},
    },
};
use watch_club_test_macros::database_test;

use super::{NO_FACTS, add_movie, create, query, titles};
use crate::support;

/// Returns Browse's query of the Movies other Users recommended to the User, from A to Z.
fn recommended_to(user: &CurrentUser) -> BrowseQuery {
    BrowseQuery {
        recommended_to: Some(user.id),
        ..query(ContentType::Movie, LibrarySort::Title)
    }
}

/// Marks the whole Content as watched by the User.
async fn mark_watched(db: &Pool, user: &CurrentUser, content_id: ContentId) {
    let context = support::app_context(db).await;
    watch_progress::mark(&context, user.id, content_id, WatchedScope::All, true)
        .await
        .unwrap();
}

#[database_test]
async fn keeps_only_what_another_user_recommended_to_the_user(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let remy = support::create_user(&db, "remy").await;
    let adelie = add_movie(&db, 1, "Adélie", NO_FACTS).await;
    let brambles = add_movie(&db, 2, "Brambles", NO_FACTS).await;
    add_movie(&db, 3, "Corvée", NO_FACTS).await;

    support::recommend(&db, &grace, adelie, &[&ada], None).await;
    // Between other Users
    support::recommend(&db, &grace, brambles, &[&remy], None).await;

    assert_eq!(titles(&db, &recommended_to(&ada)).await, ["Adélie"]);
}

#[database_test]
async fn leaves_out_what_the_user_only_recommended_to_others(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let adelie = add_movie(&db, 1, "Adélie", NO_FACTS).await;
    let brambles = add_movie(&db, 2, "Brambles", NO_FACTS).await;

    let conversation_id = support::recommend(&db, &ada, adelie, &[&grace], None).await;
    conversations::post_message(
        &support::app_context(&db).await,
        grace.id,
        conversation_id,
        MessageText::parse("Loved it").unwrap(),
    )
    .await
    .unwrap();
    // One that Grace also recommended to Ada
    support::recommend(&db, &ada, brambles, &[&grace], None).await;
    support::recommend(&db, &grace, brambles, &[&ada], None).await;

    assert_eq!(titles(&db, &recommended_to(&ada)).await, ["Brambles"]);
}

#[database_test]
async fn shows_a_content_two_users_recommended_once(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let remy = support::create_user(&db, "remy").await;
    let adelie = add_movie(&db, 1, "Adélie", NO_FACTS).await;

    support::recommend(&db, &grace, adelie, &[&ada], None).await;
    support::recommend(&db, &remy, adelie, &[&ada], None).await;

    assert_eq!(titles(&db, &recommended_to(&ada)).await, ["Adélie"]);
}

#[database_test]
async fn keeps_what_a_deleted_user_recommended(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let adelie = add_movie(&db, 1, "Adélie", NO_FACTS).await;
    support::recommend(&db, &grace, adelie, &[&ada], None).await;

    users::delete(&support::app_context(&db).await, grace.id)
        .await
        .unwrap();

    assert_eq!(titles(&db, &recommended_to(&ada)).await, ["Adélie"]);
}

#[database_test]
async fn leaves_out_a_recommended_content_outside_the_library(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let adelie = create(&db, ContentType::Movie, 1, "Adélie", NO_FACTS).await;

    support::recommend(&db, &grace, adelie, &[&ada], None).await;

    let recommended = titles(&db, &recommended_to(&ada)).await;
    assert_eq!(recommended, Vec::<String>::new());
}

#[database_test]
async fn combines_with_not_watched(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let adelie = add_movie(&db, 1, "Adélie", NO_FACTS).await;
    let brambles = add_movie(&db, 2, "Brambles", NO_FACTS).await;
    add_movie(&db, 3, "Corvée", NO_FACTS).await;
    support::recommend(&db, &grace, adelie, &[&ada], None).await;
    support::recommend(&db, &grace, brambles, &[&ada], None).await;

    mark_watched(&db, &ada, adelie).await;

    let recommended_and_not_watched = BrowseQuery {
        not_watched_by: Some(ada.id),
        ..recommended_to(&ada)
    };
    assert_eq!(
        titles(&db, &recommended_and_not_watched).await,
        ["Brambles"]
    );
}
