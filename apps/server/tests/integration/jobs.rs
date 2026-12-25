//! Queuing and cancelling jobs, which `jobs::run_due_jobs_until_idle` runs as the runner would.

mod runner;
mod schedules;

use sqlx::PgPool;
use watch_club::db::Pool;
use watch_club::{
    domain::{
        accounts::{jobs::DeleteExpiredSessions, sessions},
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

        let id = jobs::enqueue(&db, DeleteExpiredSessions {}).await.unwrap();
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

        let queued = sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM jobs"#)
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(queued, 0);
    }
}

mod enqueue_unless_unfinished {
    use super::*;

    #[database_test]
    async fn queues_the_job_once_while_it_waits_or_runs(db: PgPool) {
        let db = watch_club::db::instrument(db);

        let first = jobs::enqueue_unless_unfinished(&db, DeleteExpiredSessions {})
            .await
            .unwrap()
            .unwrap();
        let while_waiting = jobs::enqueue_unless_unfinished(&db, DeleteExpiredSessions {})
            .await
            .unwrap();
        sqlx::query!(
            "UPDATE jobs SET state = 'executing', attempt = 1, attempted_at = now() WHERE id = $1",
            first as JobId,
        )
        .execute(&db)
        .await
        .unwrap();
        let while_running = jobs::enqueue_unless_unfinished(&db, DeleteExpiredSessions {})
            .await
            .unwrap();

        assert_eq!(while_waiting, None);
        assert_eq!(while_running, None);
    }

    #[database_test]
    async fn queues_the_job_again_once_it_finished(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let first = jobs::enqueue(&db, DeleteExpiredSessions {}).await.unwrap();
        jobs::run_due_jobs_until_idle(&support::app_context(&db).await)
            .await
            .unwrap();

        let second = jobs::enqueue_unless_unfinished(&db, DeleteExpiredSessions {})
            .await
            .unwrap()
            .unwrap();

        assert_ne!(first, second);
        assert_eq!(job_state(&db, second).await, (JobState::Available, 0));
    }

    #[database_test]
    async fn queues_the_job_next_to_another_kind(db: PgPool) {
        let db = watch_club::db::instrument(db);
        jobs::enqueue(&db, QueueMediaImports {}).await.unwrap();

        let queued = jobs::enqueue_unless_unfinished(&db, DeleteExpiredSessions {})
            .await
            .unwrap();

        assert!(queued.is_some());
    }
}

mod cancel {
    use super::*;

    #[database_test]
    async fn cancels_a_queued_job(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let id = jobs::enqueue(&db, DeleteExpiredSessions {}).await.unwrap();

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
        let id = jobs::enqueue(&db, DeleteExpiredSessions {}).await.unwrap();
        jobs::run_due_jobs_until_idle(&support::app_context(&db).await)
            .await
            .unwrap();

        let cancelled = jobs::cancel(&db, id).await.unwrap();

        assert!(!cancelled);
        assert_eq!(job_state(&db, id).await, (JobState::Completed, 1));
    }
}
