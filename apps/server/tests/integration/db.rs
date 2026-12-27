//! The pool of connections to the app's database.

use std::{future::poll_fn, pin::pin, task::Poll};

use sqlx::{PgPool, postgres::PgPoolOptions};
use watch_club::db::Pool;
use watch_club_test_macros::database_test;

use crate::support;

/// How many times the test tries to cancel `begin` in time.
const MAX_CANCEL_ATTEMPTS: usize = 20;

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

    let mut attempts = 1;
    while !cancel_begin_once_open(&one_connection, &other_connections).await {
        assert!(
            attempts < MAX_CANCEL_ATTEMPTS,
            "`begin` ended before the test could cancel it, in each of {attempts} attempts"
        );
        attempts += 1;
    }

    let ada = support::create_user(&one_connection, "ada").await;

    let saved_users = sqlx::query_scalar!("SELECT id FROM users")
        .fetch_all(&other_connections)
        .await
        .unwrap();
    assert_eq!(saved_users, [ada.id], "the write was never committed");
}

/// Cancels `begin` once Postgres opened the transaction, before the server reads its answer. Returns
/// false if the server read it first, as can happen on a busy machine.
async fn cancel_begin_once_open(one_connection: &Pool, other_connections: &Pool) -> bool {
    let mut begin = pin!(one_connection.begin());
    loop {
        let begin_progress = poll_fn(|context| Poll::Ready(begin.as_mut().poll(context))).await;
        if let Poll::Ready(transaction) = begin_progress {
            // Waits for the rollback, or the next attempt could take this transaction for its own
            transaction.unwrap().rollback().await.unwrap();
            return false;
        }

        if is_a_transaction_open(other_connections).await {
            return true;
        }
    }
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
