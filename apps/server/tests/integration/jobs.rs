//! Queuing and cancelling jobs, which `jobs::run_due_jobs_until_idle` runs as the runner would.

mod runner;
mod schedules;

use std::time::Duration;

use futures_util::future::join_all;
use sqlx::PgPool;
use tokio::time;
use uuid::Uuid;
use watch_club::db::Pool;
use watch_club::{
    domain::{
        accounts::{jobs::DeleteExpiredSessions, sessions},
        contents::{ContentId, jobs::RefreshContent},
        requests::jobs::SubmitContentRequest,
        sources::jobs::QueueMediaImports,
    },
    jobs::{self, JobId, JobState},
};
use watch_club_test_macros::database_test;

use crate::support::{self, PASSWORD};

/// Returns the job's state, and the number of times it started.
async fn job_state(db: &Pool, id: JobId) -> (JobState, i16) {
    let job = sqlx::query!("SELECT state, attempt FROM jobs WHERE id = $1", id as JobId)
        .fetch_one(db)
        .await
        .unwrap();
    (job.state, job.attempt)
}

/// Returns the number of jobs, finished or not.
async fn job_count(db: &Pool) -> i64 {
    sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM jobs"#)
        .fetch_one(db)
        .await
        .unwrap()
}

/// Returns the ID of a Content that doesn't exist, another one each time.
fn unknown_content_id() -> ContentId {
    serde_json::from_value(Uuid::new_v4().to_string().into()).unwrap()
}

mod enqueue {
    use super::*;

    #[database_test]
    async fn queues_the_job_for_the_runner(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "ada").await;
        sessions::sign_in(&support::app_context(&db).await, "ada", PASSWORD.into())
            .await
            .unwrap();
        support::expire_sessions(&db, user.id).await;

        let id = jobs::enqueue(&db, DeleteExpiredSessions {})
            .await
            .unwrap()
            .unwrap();
        jobs::run_due_jobs_until_idle(&support::app_context(&db).await)
            .await
            .unwrap();

        assert_eq!(job_state(&db, id).await, (JobState::Completed, 1));
        let sessions = sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM sessions"#)
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(sessions, 0);
    }

    #[database_test]
    async fn queues_nothing_when_the_transaction_rolls_back(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let mut transaction = db.begin().await.unwrap();

        jobs::enqueue(&mut transaction, DeleteExpiredSessions {})
            .await
            .unwrap();
        transaction.rollback().await.unwrap();

        assert_eq!(job_count(&db).await, 0);
    }

    #[database_test]
    async fn queues_a_job_that_isnt_unique_each_time(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let content_id = unknown_content_id();

        let first = jobs::enqueue(&db, SubmitContentRequest { content_id })
            .await
            .unwrap();
        let second = jobs::enqueue(&db, SubmitContentRequest { content_id })
            .await
            .unwrap();

        assert!(first.is_some());
        assert!(second.is_some());
        assert_eq!(job_count(&db).await, 2);
    }
}

mod enqueue_a_unique_job {
    use super::*;

    /// Starts the job's first attempt, as when the runner claims it.
    async fn mark_running(db: &Pool, id: JobId) {
        sqlx::query!(
            r#"
            UPDATE jobs SET state = 'executing', attempt = 1, attempted_at = now()
            WHERE id = $1
            "#,
            id as JobId,
        )
        .execute(db)
        .await
        .unwrap();
    }

    /// Puts the running job back in its queue, as when its attempt fails with others left.
    async fn mark_waiting_for_retry(db: &Pool, id: JobId) {
        sqlx::query!(
            r#"
            UPDATE jobs SET state = 'available', run_at = now() + interval '1 minute'
            WHERE id = $1
            "#,
            id as JobId,
        )
        .execute(db)
        .await
        .unwrap();
    }

    /// Ends the running job as `Completed` or `Failed`, as when its last attempt ends.
    async fn mark_finished(db: &Pool, id: JobId, state: JobState) {
        sqlx::query!(
            "UPDATE jobs SET state = $2, finished_at = now() WHERE id = $1",
            id as JobId,
            state as JobState,
        )
        .execute(db)
        .await
        .unwrap();
    }

    /// Returns once a query of the test's database waits for another transaction to end.
    async fn wait_for_a_blocked_query(db: &Pool) {
        let blocked = async {
            loop {
                let is_blocked = sqlx::query_scalar!(
                    r#"
                    SELECT EXISTS (
                        SELECT FROM pg_stat_activity
                        WHERE datname = current_database() AND wait_event = 'transactionid'
                    ) AS "is_blocked!"
                    "#
                )
                .fetch_one(db)
                .await
                .unwrap();
                if is_blocked {
                    return;
                }
                time::sleep(Duration::from_millis(10)).await;
            }
        };
        time::timeout(Duration::from_secs(10), blocked)
            .await
            .expect("a query waits for another transaction");
    }

    #[database_test]
    async fn queues_it_once_while_it_waits_or_runs(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let content_id = unknown_content_id();
        let first = jobs::enqueue(&db, RefreshContent { content_id })
            .await
            .unwrap()
            .unwrap();

        let while_waiting = jobs::enqueue(&db, RefreshContent { content_id })
            .await
            .unwrap();
        mark_running(&db, first).await;
        let while_running = jobs::enqueue(&db, RefreshContent { content_id })
            .await
            .unwrap();
        mark_waiting_for_retry(&db, first).await;
        let while_waiting_for_a_retry = jobs::enqueue(&db, RefreshContent { content_id })
            .await
            .unwrap();

        assert_eq!(while_waiting, None);
        assert_eq!(while_running, None);
        assert_eq!(while_waiting_for_a_retry, None);
        assert_eq!(job_count(&db).await, 1);
    }

    #[database_test]
    async fn queues_it_again_once_it_finished(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let content_id = unknown_content_id();

        let completed = jobs::enqueue(&db, RefreshContent { content_id })
            .await
            .unwrap()
            .expect("queues the first job");
        mark_running(&db, completed).await;
        mark_finished(&db, completed, JobState::Completed).await;

        let failed = jobs::enqueue(&db, RefreshContent { content_id })
            .await
            .unwrap()
            .expect("queues it again once it completed");
        mark_running(&db, failed).await;
        mark_finished(&db, failed, JobState::Failed).await;

        let cancelled = jobs::enqueue(&db, RefreshContent { content_id })
            .await
            .unwrap()
            .expect("queues it again once it failed");
        assert!(jobs::cancel(&db, cancelled).await.unwrap());

        jobs::enqueue(&db, RefreshContent { content_id })
            .await
            .unwrap()
            .expect("queues it again once it was cancelled");
        assert_eq!(job_count(&db).await, 4);
    }

    #[database_test]
    async fn queues_it_next_to_other_arguments_and_other_kinds(db: PgPool) {
        let db = watch_club::db::instrument(db);

        for _ in 0..2 {
            let content_id = unknown_content_id();
            let queued = jobs::enqueue(&db, RefreshContent { content_id })
                .await
                .unwrap();
            assert!(queued.is_some());
        }
        // Both have no arguments
        let sessions = jobs::enqueue(&db, DeleteExpiredSessions {}).await.unwrap();
        let imports = jobs::enqueue(&db, QueueMediaImports {}).await.unwrap();

        assert!(sessions.is_some());
        assert!(imports.is_some());
    }

    #[database_test]
    async fn queues_it_once_when_many_calls_race(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let content_id = unknown_content_id();

        let calls = (0..40).map(|_| jobs::enqueue(&db, RefreshContent { content_id }));
        let queued = join_all(calls).await;

        let ids: Vec<JobId> = queued.into_iter().filter_map(Result::unwrap).collect();
        assert_eq!(ids.len(), 1);
        assert_eq!(job_count(&db).await, 1);
    }

    #[database_test]
    async fn queues_nothing_when_the_transaction_that_queued_it_commits(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let content_id = unknown_content_id();
        let mut transaction = db.begin().await.unwrap();
        jobs::enqueue(&mut transaction, RefreshContent { content_id })
            .await
            .unwrap()
            .unwrap();

        let (second, ()) = tokio::join!(jobs::enqueue(&db, RefreshContent { content_id }), async {
            wait_for_a_blocked_query(&db).await;
            transaction.commit().await.unwrap();
        });

        assert_eq!(second.unwrap(), None);
        assert_eq!(job_count(&db).await, 1);
    }

    #[database_test]
    async fn queues_it_when_the_transaction_that_queued_it_rolls_back(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let content_id = unknown_content_id();
        let mut transaction = db.begin().await.unwrap();
        jobs::enqueue(&mut transaction, RefreshContent { content_id })
            .await
            .unwrap()
            .unwrap();

        let (second, ()) = tokio::join!(jobs::enqueue(&db, RefreshContent { content_id }), async {
            wait_for_a_blocked_query(&db).await;
            transaction.rollback().await.unwrap();
        });

        let id = second.unwrap().unwrap();
        assert_eq!(job_state(&db, id).await, (JobState::Available, 0));
        assert_eq!(job_count(&db).await, 1);
    }
}

mod cancel {
    use super::*;

    #[database_test]
    async fn cancels_a_queued_job(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let id = jobs::enqueue(&db, DeleteExpiredSessions {})
            .await
            .unwrap()
            .unwrap();

        let cancelled = jobs::cancel(&db, id).await.unwrap();
        jobs::run_due_jobs_until_idle(&support::app_context(&db).await)
            .await
            .unwrap();

        assert!(cancelled);
        assert_eq!(job_state(&db, id).await, (JobState::Cancelled, 0));
    }

    #[database_test]
    async fn is_too_late_once_the_job_ran(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let id = jobs::enqueue(&db, DeleteExpiredSessions {})
            .await
            .unwrap()
            .unwrap();
        jobs::run_due_jobs_until_idle(&support::app_context(&db).await)
            .await
            .unwrap();

        let cancelled = jobs::cancel(&db, id).await.unwrap();

        assert!(!cancelled);
        assert_eq!(job_state(&db, id).await, (JobState::Completed, 1));
    }
}
