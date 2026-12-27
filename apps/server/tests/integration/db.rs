//! The pool of connections to the app's database.

use std::{
    future::{Future, poll_fn},
    pin::{Pin, pin},
    task::Poll,
};

use sqlx::{PgPool, postgres::PgPoolOptions};
use watch_club::db::Pool;
use watch_club_test_macros::database_test;

use crate::support;

/// A browser that disconnects cancels its request, at any await.
#[database_test]
async fn saves_the_writes_that_follow_a_request_cancelled_as_its_transaction_starts(db: PgPool) {
    let other_connections = watch_club::db::instrument(db.clone());
    // One connection, so that the write reuses the cancelled request's
    let one_connection = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(db.connect_options().as_ref().clone())
        .await
        .unwrap();
    let one_connection = watch_club::db::instrument(one_connection);

    // Cancelled once Postgres started the transaction, before the server reads its answer
    {
        let mut begin = pin!(one_connection.begin());
        while !is_a_transaction_open(&other_connections).await {
            poll_until_woken(begin.as_mut()).await;
        }
    }
    let ada = support::create_user(&one_connection, "ada").await;

    let saved_users = sqlx::query_scalar!("SELECT id FROM users")
        .fetch_all(&other_connections)
        .await
        .unwrap();
    assert_eq!(saved_users, [ada.id], "the write was never committed");
}

/// Polls the future once, then waits until it can go on, without polling it again.
async fn poll_until_woken<T>(mut future: Pin<&mut impl Future<Output = T>>) {
    let mut is_polled = false;
    poll_fn(|context| {
        if is_polled {
            return Poll::Ready(());
        }
        is_polled = true;
        assert!(
            future.as_mut().poll(context).is_pending(),
            "the future ended before the test could cancel it"
        );
        Poll::Pending
    })
    .await;
}

/// Says whether a connection to the test's database waits for the next query of its transaction.
async fn is_a_transaction_open(db: &Pool) -> bool {
    sqlx::query_scalar!(
        r#"
        SELECT EXISTS (
            SELECT FROM pg_stat_activity
            WHERE datname = current_database() AND state = 'idle in transaction'
        ) AS "is_open!"
        "#,
    )
    .fetch_one(db)
    .await
    .unwrap()
}
