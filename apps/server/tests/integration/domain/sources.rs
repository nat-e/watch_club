//! Sources, through `domain::sources`: listing, finding and deleting them, whatever their Source
//! Type. `filesystem` and `servarr` test creating and updating each type's, and `servarr` the
//! connection to the apps and their calls.

mod filesystem;
mod media_imports;
mod servarr;

use futures_util::{FutureExt as _, StreamExt as _};
use sqlx::PgPool;
use watch_club::{
    changes::Change,
    db::Pool,
    domain::{
        contents::MediaType,
        sources::{self, DeleteSourceError, Source, SourceId},
    },
    utils::filesystem::AbsoluteFolder,
};
use watch_club_test_macros::database_test;

use crate::support::{self, FakeServarr};

/// Folders that exist wherever the tests run
const FOLDER: &str = env!("CARGO_MANIFEST_DIR");
const OTHER_FOLDER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src");

/// Creates a Filesystem Source of movies in this folder, which must exist.
async fn create_movies_folder(db: &Pool, path: &str) -> Source {
    let path = AbsoluteFolder::parse(path).await.unwrap();
    sources::filesystem::create(&support::app_context(db).await, MediaType::Movie, path)
        .await
        .unwrap()
}

/// Creates a Source of this fake app, with its API key.
async fn create_app_source(db: &Pool, app: &FakeServarr) -> Source {
    sources::servarr::create(
        &support::app_context(db).await,
        app.source_configuration(),
        &app.api_key(),
    )
    .await
    .unwrap()
}

/// Returns the ID that a deleted Source had.
async fn deleted_source_id(db: &Pool) -> SourceId {
    let source = create_movies_folder(db, FOLDER).await;
    sources::delete(&support::app_context(db).await, source.id())
        .await
        .unwrap();
    source.id()
}

#[database_test]
async fn lists_the_sources_oldest_first(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let radarr = FakeServarr::radarr().await;
    let first = create_movies_folder(&db, OTHER_FOLDER).await;
    let second = create_app_source(&db, &radarr).await;
    let third = create_movies_folder(&db, FOLDER).await;

    let listed = sources::list(&db).await.unwrap();

    assert_eq!(listed, [first, second, third]);
}

#[database_test]
async fn gets_a_source_by_its_id(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let source = create_movies_folder(&db, FOLDER).await;
    let deleted = deleted_source_id(&db).await;

    assert_eq!(sources::get(&db, source.id()).await.unwrap(), Some(source));
    assert_eq!(sources::get(&db, deleted).await.unwrap(), None);
}

#[database_test]
async fn deletes_the_source(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let kept = create_movies_folder(&db, FOLDER).await;
    let deleted = create_movies_folder(&db, OTHER_FOLDER).await;

    sources::delete(&support::app_context(&db).await, deleted.id())
        .await
        .unwrap();

    assert_eq!(sources::list(&db).await.unwrap(), [kept]);
}

#[database_test]
async fn tells_every_app_that_what_contents_offer_changed_when_a_source_comes_or_goes(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let user = support::create_user(&db, "remy").await;
    let radarr = FakeServarr::radarr().await;
    let mut changes = Box::pin(context.changes.subscribe(&user));

    let source =
        sources::servarr::create(&context, radarr.source_configuration(), &radarr.api_key())
            .await
            .unwrap();
    let after_creating = changes.next().now_or_never().flatten();
    sources::delete(&context, source.id()).await.unwrap();
    let after_deleting = changes.next().now_or_never().flatten();

    assert_eq!(after_creating, Some(Change::EveryAvailability));
    assert_eq!(after_deleting, Some(Change::EveryAvailability));
}

#[database_test]
async fn tells_the_apps_nothing_when_no_content_offers_something_else(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let user = support::create_user(&db, "remy").await;
    let missing_id = deleted_source_id(&db).await;
    let radarr = FakeServarr::radarr().await;
    let app_source = create_app_source(&db, &radarr).await;
    let mut changes = Box::pin(context.changes.subscribe(&user));

    // A folder downloads nothing, and an update never changes a Source's type
    let folder = AbsoluteFolder::parse(FOLDER).await.unwrap();
    sources::filesystem::create(&context, MediaType::Movie, folder)
        .await
        .unwrap();
    sources::servarr::update(
        &context,
        app_source.id(),
        radarr.source_configuration(),
        None,
    )
    .await
    .unwrap();
    sources::delete(&context, missing_id).await.unwrap_err();

    assert_eq!(changes.next().now_or_never(), None);
}

#[database_test]
async fn fails_to_delete_a_source_that_doesnt_exist(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let id = deleted_source_id(&db).await;

    let result = sources::delete(&support::app_context(&db).await, id).await;

    assert!(
        matches!(result, Err(DeleteSourceError::NotFound)),
        "{result:?}"
    );
}
