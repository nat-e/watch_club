//! The jobs that run on a schedule, through `jobs::run_due_jobs_until_idle`, with the weekly cleanup of
//! expired sessions as the example.

use sqlx::PgPool;
use watch_club::db::Pool;
use watch_club::{
    domain::accounts::jobs::DeleteExpiredSessions,
    jobs::{self, JobId},
};
use watch_club_test_macros::database_test;

use crate::support;

/// Returns the kinds of the jobs in the queue, finished or not, but the refresh of the Content
/// Requests: it runs every 30 seconds, so a test can catch one of its runs.
async fn job_kinds(db: &Pool) -> Vec<String> {
    sqlx::query_scalar!("SELECT kind FROM jobs WHERE kind <> 'refresh_content_requests'")
        .fetch_all(db)
        .await
        .unwrap()
}

/// Returns whether the weekly cleanup of expired sessions runs next on the coming Sunday at 03:00
/// UTC.
async fn runs_next_on_the_coming_sunday(db: &Pool) -> bool {
    sqlx::query_scalar!(
        r#"
        SELECT
            next_run_at > now()
            AND next_run_at <= now() + interval '7 days'
            AND to_char(next_run_at AT TIME ZONE 'UTC', 'Dy HH24:MI:SS') = 'Sun 03:00:00'
            AS "is_coming_sunday!"
        FROM job_schedules
        WHERE name = 'delete_expired_sessions'
        "#
    )
    .fetch_one(db)
    .await
    .unwrap()
}

/// Sets the next run of the weekly cleanup of expired sessions to now plus the interval, such as
/// `-3 weeks`.
async fn set_next_run_from_now(db: &Pool, interval: &str) {
    sqlx::query!(
        r#"
        UPDATE job_schedules SET next_run_at = now() + $1::text::interval
        WHERE name = 'delete_expired_sessions'
        "#,
        interval,
    )
    .execute(db)
    .await
    .unwrap();
}

mod run_due_jobs_until_idle {
    use super::*;

    #[database_test]
    async fn schedules_the_next_run_without_queuing_the_job(db: PgPool) {
        let db = watch_club::db::instrument(db);
        jobs::run_due_jobs_until_idle(&support::app_context(&db).await)
            .await
            .unwrap();

        assert!(runs_next_on_the_coming_sunday(&db).await);
        assert_eq!(job_kinds(&db).await, Vec::<String>::new());
    }

    #[database_test]
    async fn queues_the_job_once_when_its_run_comes(db: PgPool) {
        let db = watch_club::db::instrument(db);
        jobs::run_due_jobs_until_idle(&support::app_context(&db).await)
            .await
            .unwrap();
        set_next_run_from_now(&db, "-1 minute").await;

        let context = support::app_context(&db).await;
        let runs = tokio::join!(
            jobs::run_due_jobs_until_idle(&context),
            jobs::run_due_jobs_until_idle(&context)
        );

        runs.0.unwrap();
        runs.1.unwrap();
        assert_eq!(job_kinds(&db).await, ["delete_expired_sessions"]);
        assert!(runs_next_on_the_coming_sunday(&db).await);
    }

    #[database_test]
    async fn queues_the_job_once_after_missing_several_runs(db: PgPool) {
        let db = watch_club::db::instrument(db);
        jobs::run_due_jobs_until_idle(&support::app_context(&db).await)
            .await
            .unwrap();
        set_next_run_from_now(&db, "-3 weeks").await;

        jobs::run_due_jobs_until_idle(&support::app_context(&db).await)
            .await
            .unwrap();

        assert_eq!(job_kinds(&db).await, ["delete_expired_sessions"]);
        assert!(runs_next_on_the_coming_sunday(&db).await);
    }

    #[database_test]
    async fn moves_the_next_run_when_the_cron_expression_changes(db: PgPool) {
        let db = watch_club::db::instrument(db);
        jobs::run_due_jobs_until_idle(&support::app_context(&db).await)
            .await
            .unwrap();
        sqlx::query!(
            r#"
            UPDATE job_schedules
            SET cron = '0 0 1 1 *', next_run_at = now() + interval '1 year'
            WHERE name = 'delete_expired_sessions'
            "#
        )
        .execute(&db)
        .await
        .unwrap();

        jobs::run_due_jobs_until_idle(&support::app_context(&db).await)
            .await
            .unwrap();

        let cron = sqlx::query_scalar!(
            "SELECT cron FROM job_schedules WHERE name = 'delete_expired_sessions'"
        )
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!(cron, "0 3 * * SUN");
        assert!(runs_next_on_the_coming_sunday(&db).await);
    }

    #[database_test]
    async fn deletes_the_schedules_that_are_gone_from_the_code(db: PgPool) {
        let db = watch_club::db::instrument(db);
        sqlx::query!(
            r#"
            INSERT INTO job_schedules (name, cron, next_run_at)
            VALUES ('retired', '* * * * *', now() - interval '1 minute')
            "#
        )
        .execute(&db)
        .await
        .unwrap();

        jobs::run_due_jobs_until_idle(&support::app_context(&db).await)
            .await
            .unwrap();

        let names = sqlx::query_scalar!("SELECT name FROM job_schedules ORDER BY name")
            .fetch_all(&db)
            .await
            .unwrap();
        assert_eq!(
            names,
            [
                "delete_expired_sessions",
                "find_markers",
                "make_thumbnails",
                "queue_media_imports",
                "refresh_content_requests"
            ]
        );
        assert_eq!(job_kinds(&db).await, Vec::<String>::new());
    }

    #[database_test]
    async fn skips_a_run_while_the_last_one_waits(db: PgPool) {
        let db = watch_club::db::instrument(db);
        jobs::run_due_jobs_until_idle(&support::app_context(&db).await)
            .await
            .unwrap();
        let last_run = jobs::enqueue(&db, DeleteExpiredSessions {})
            .await
            .unwrap()
            .unwrap();
        // It waits for a retry, in an hour
        sqlx::query!(
            r#"
            UPDATE jobs
            SET run_at = now() + interval '1 hour', attempt = 1, attempted_at = now()
            WHERE id = $1
            "#,
            last_run as JobId,
        )
        .execute(&db)
        .await
        .unwrap();
        set_next_run_from_now(&db, "-1 minute").await;

        jobs::run_due_jobs_until_idle(&support::app_context(&db).await)
            .await
            .unwrap();

        assert_eq!(job_kinds(&db).await, ["delete_expired_sessions"]);
        assert!(runs_next_on_the_coming_sunday(&db).await);
    }

    #[database_test]
    async fn skips_a_run_while_the_last_one_runs(db: PgPool) {
        let db = watch_club::db::instrument(db);
        jobs::run_due_jobs_until_idle(&support::app_context(&db).await)
            .await
            .unwrap();
        let last_run = jobs::enqueue(&db, DeleteExpiredSessions {})
            .await
            .unwrap()
            .unwrap();
        sqlx::query!(
            r#"
            UPDATE jobs
            SET state = 'executing', attempt = 1, attempted_at = now()
            WHERE id = $1
            "#,
            last_run as JobId,
        )
        .execute(&db)
        .await
        .unwrap();
        set_next_run_from_now(&db, "-1 minute").await;

        jobs::run_due_jobs_until_idle(&support::app_context(&db).await)
            .await
            .unwrap();

        assert_eq!(job_kinds(&db).await, ["delete_expired_sessions"]);
        assert!(runs_next_on_the_coming_sunday(&db).await);
    }

    #[database_test]
    async fn runs_a_schedule_with_seconds_on_its_seconds(db: PgPool) {
        let db = watch_club::db::instrument(db);
        jobs::run_due_jobs_until_idle(&support::app_context(&db).await)
            .await
            .unwrap();
        sqlx::query!(
            r#"
            UPDATE job_schedules SET next_run_at = now() - interval '1 second'
            WHERE name = 'refresh_content_requests'
            "#
        )
        .execute(&db)
        .await
        .unwrap();

        jobs::run_due_jobs_until_idle(&support::app_context(&db).await)
            .await
            .unwrap();

        let run = sqlx::query!(
            r#"
            SELECT
                (SELECT count(*) FROM jobs WHERE kind = 'refresh_content_requests') AS "runs!",
                extract(second FROM next_run_at)::integer % 30 = 0
                    AND next_run_at > now()
                    AND next_run_at <= now() + interval '30 seconds'
                    AS "is_on_the_next_30_seconds!"
            FROM job_schedules
            WHERE name = 'refresh_content_requests'
            "#
        )
        .fetch_one(&db)
        .await
        .unwrap();
        assert!(run.runs >= 1);
        assert!(run.is_on_the_next_30_seconds);
    }
}
