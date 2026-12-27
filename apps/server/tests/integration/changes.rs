//! The changes a User's stream reads: those for them, until it falls behind or the server stops.

use futures_util::{StreamExt as _, stream::BoxStream};
use sqlx::PgPool;
use tokio_util::sync::CancellationToken;
use watch_club::{
    AppContext,
    changes::{Audience, Change, Changes},
    domain::contents::{ContentId, ContentType},
};
use watch_club_test_macros::database_test;

use crate::support;

#[database_test]
async fn reads_the_changes_for_everyone_and_for_the_user(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let adelie = availability(&db, "9000001", "Adélie").await;
    let cinder_cove = availability(&db, "9000002", "Cinder Cove").await;
    let mut stream = Box::pin(context.changes.subscribe(&ada));

    context.changes.publish(adelie, Audience::User(grace.id));
    context
        .changes
        .publish(adelie, Audience::InstanceAdministrator);
    context.changes.publish(adelie, Audience::User(ada.id));
    context.changes.publish(cinder_cove, Audience::Everyone);

    // The changes for the other User and for the Instance Administrator are left out
    assert_eq!(stream.next().await, Some(adelie));
    assert_eq!(stream.next().await, Some(cinder_cove));
}

#[database_test]
async fn reads_the_changes_for_the_instance_administrator(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let administrator = support::create_instance_administrator(&db).await;
    let adelie = availability(&db, "9000001", "Adélie").await;
    let mut stream = Box::pin(context.changes.subscribe(&administrator));

    context
        .changes
        .publish(adelie, Audience::InstanceAdministrator);

    assert_eq!(stream.next().await, Some(adelie));
}

#[database_test]
async fn ends_the_stream_that_fell_behind(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let adelie = availability(&db, "9000001", "Adélie").await;
    let mut stream: BoxStream<Change> = Box::pin(context.changes.subscribe(&ada));

    // More changes than a stream can fall behind by: its app can only catch up by reloading what
    // it shows
    for _ in 0..1_000 {
        context.changes.publish(adelie, Audience::Everyone);
    }

    assert_eq!(stream.next().await, None);
}

#[database_test]
async fn ends_the_streams_when_the_server_stops(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let shutdown = CancellationToken::new();
    let context = AppContext {
        changes: Changes::new(shutdown.clone()),
        ..support::app_context(&db).await
    };
    let ada = support::create_user(&db, "ada").await;
    let mut stream: BoxStream<Change> = Box::pin(context.changes.subscribe(&ada));

    shutdown.cancel();

    assert_eq!(stream.next().await, None);
}

/// Creates a Movie, and returns the change of what its Play or Request button offers.
async fn availability(db: &watch_club::db::Pool, external_id: &str, title: &str) -> Change {
    let content_id: ContentId =
        support::create_content(db, ContentType::Movie, external_id, title, None).await;
    Change::Availability { content_id }
}
