//! The runner, which runs the queued jobs inside the server: each queue's jobs in parallel up to
//! its limit, with retries, and the maintenance that queues the scheduled jobs every second, and
//! every minute rescues the jobs a crash left running and deletes old ones.

use std::{panic::AssertUnwindSafe, time::Duration};

use anyhow::{Context, anyhow};
use futures_util::{FutureExt, future};
use sqlx_otel::QueryAnnotateExt;
use tokio::{
    task::{JoinError, JoinSet},
    time::{self, MissedTickBehavior},
};
use tokio_util::sync::CancellationToken;
use tracing::Level;

use super::{AnyJob, ClaimedJob, JobError, JobId, JobState, Queue, schedules};
use crate::{AppContext, db::Pool, error, observability};

/// The time after which a job still `executing` counts as left behind by a crash, or by a shutdown
/// that didn't wait for it, and runs again.
const RESCUE_AFTER: Duration = Duration::from_hours(1);

/// The longest an attempt runs, whatever the job's `TIMEOUT`: shorter than `RESCUE_AFTER`, so that
/// a job still running is never rescued and started a second time.
const MAX_TIMEOUT: Duration = RESCUE_AFTER.saturating_sub(Duration::from_mins(1));

/// The time an idle queue waits before it looks for due jobs again.
const POLL_INTERVAL: Duration = Duration::from_secs(1);

/// The time between two looks for due scheduled jobs, which is as late as one can be queued.
const SCHEDULE_INTERVAL: Duration = Duration::from_secs(1);

/// The time between two rounds of the rest of the maintenance.
const MAINTENANCE_INTERVAL: Duration = Duration::from_mins(1);

/// The time finished jobs are kept, to look into what happened.
const KEEP_FINISHED: Duration = Duration::from_hours(7 * 24);

/// The time the runner has to stop once shutdown is requested: less than the 10 s `docker stop`
/// waits before it kills the server.
const SHUTDOWN_WAIT: Duration = Duration::from_secs(8);

/// Runs the queued jobs until `shutdown` is cancelled, then waits up to 8 s for the running ones.
/// Those still running then stay `executing` until they're rescued.
pub async fn run(context: AppContext, shutdown: CancellationToken) -> anyhow::Result<()> {
    let db = &context.db;
    let jobs = async {
        observability::without_export(schedules::sync_schedules(db)).await?;
        let queues =
            future::join_all(Queue::ALL.map(|queue| run_queue(&context, queue, &shutdown)));
        tokio::join!(queues, maintain(db, &shutdown));
        Ok(())
    };
    let deadline = async {
        shutdown.cancelled().await;
        time::sleep(SHUTDOWN_WAIT).await;
    };
    tokio::select! {
        run_result = jobs => run_result,
        // Drops the jobs future, which stops the jobs still running
        () = deadline => {
            tracing::event!(
                name: "jobs.shutdown.timed_out",
                Level::WARN,
                "stopped the jobs still running at shutdown, which will run again later",
            );
            Ok(())
        }
    }
}

/// Does at once what the runner does over time, for tests: syncs the schedules, runs the
/// maintenance, then runs the due jobs one at a time, queue by queue, in the order the runner
/// claims them, until none is left.
pub async fn run_due_jobs_until_idle(context: &AppContext) -> anyhow::Result<()> {
    let db = &context.db;
    schedules::sync_schedules(db).await?;
    schedules::enqueue_due(db).await?;
    run_maintenance(db).await?;

    // Again until no queue has a due job, as a job can queue another in a queue that already ran
    loop {
        let mut has_run_a_job = false;
        for queue in Queue::ALL {
            while let Some(job) = claim_jobs(db, queue, 1).await?.pop() {
                run_job(context, job).await;
                has_run_a_job = true;
            }
        }
        if !has_run_a_job {
            return Ok(());
        }
    }
}

/// Claims the queue's due jobs whenever it has room, and runs each in its own task, until
/// `shutdown` is cancelled. Then waits for the running jobs.
async fn run_queue(context: &AppContext, queue: Queue, shutdown: &CancellationToken) {
    let mut running_jobs = JoinSet::new();
    loop {
        while let Some(task_result) = running_jobs.try_join_next() {
            log_panic(task_result);
        }
        let free_slots = queue.limit() - running_jobs.len();
        let claimed = if free_slots == 0 {
            Vec::new()
        } else {
            observability::without_export(claim_jobs(&context.db, queue, free_slots))
                .await
                .unwrap_or_else(|error| {
                    tracing::event!(
                        name: "jobs.claim.failed",
                        Level::ERROR,
                        job.queue = queue.name(),
                        exception.message = %format_args!("{error:#}"),
                        "failed to claim jobs",
                    );
                    Vec::new()
                })
        };
        // Free slots left over: the queue has no other due job for now
        let queue_empty = claimed.len() < free_slots;
        for job in claimed {
            let context = context.clone();
            running_jobs.spawn(async move { run_job(&context, job).await });
        }
        tokio::select! {
            () = shutdown.cancelled() => break,
            () = time::sleep(POLL_INTERVAL), if queue_empty => {}
            Some(task_result) = running_jobs.join_next(), if !queue_empty => log_panic(task_result),
        }
    }
    while let Some(task_result) = running_jobs.join_next().await {
        log_panic(task_result);
    }
}

/// Logs the panic of a job's task. `run_attempt` catches the job's own panics, so this one comes from
/// the runner's code around the job, which then stays `executing` until it's rescued.
fn log_panic(task_result: Result<(), JoinError>) {
    if let Err(error) = task_result {
        tracing::event!(
            name: "jobs.task.panicked",
            Level::ERROR,
            exception.message = %format_args!("{error:#}"),
            "the runner panicked around a job, which will run again later",
        );
    }
}

/// Claims up to `limit` of the queue's due jobs, by priority and then by time. No other claim gets
/// them, even from another server.
async fn claim_jobs(db: &Pool, queue: Queue, limit: usize) -> anyhow::Result<Vec<ClaimedJob>> {
    let limit = i64::try_from(limit).expect("a queue's limit is small");
    let jobs = sqlx::query_as!(
        ClaimedJob,
        r#"
        UPDATE jobs
        SET state = 'executing', attempt = attempt + 1, attempted_at = now()
        WHERE id IN (
            SELECT id
            FROM jobs
            WHERE queue = $1 AND state = 'available' AND run_at <= now()
            ORDER BY priority, run_at, id
            LIMIT $2
            FOR UPDATE SKIP LOCKED
        )
        RETURNING id, kind, queue, args, attempt, max_attempts
        "#,
        queue as Queue,
        limit,
    )
    .with_operation("UPDATE", "jobs")
    .fetch_all(db)
    // Without a context of its own: the runner's log already says that claiming failed
    .await?;
    Ok(jobs)
}

/// Runs a claimed job, and saves how its attempt ended. A job that doesn't read, such as one of a
/// kind that no longer exists, fails for good: reading it again would fail the same way.
async fn run_job(context: &AppContext, mut job: ClaimedJob) {
    let args = job.args.take();
    let run = async {
        let outcome = match AnyJob::from_row(&job.kind, args) {
            Ok(any_job) => {
                let timeout = any_job.timeout().min(MAX_TIMEOUT);
                run_attempt(timeout, any_job.run(context)).await
            }
            Err(error) => Err(JobError::NonRetryable(
                error.context("failed to read the job"),
            )),
        };
        save_outcome(&context.db, &job, outcome).await
    };
    super::observability::instrument(&job, run).await;
}

/// Runs a job's work under its timeout, and returns how it ended. A panic or a timeout counts as a
/// failed attempt, and the runner goes on, as the server does after a panicking request: see
/// `routes`.
async fn run_attempt(
    timeout: Duration,
    work: impl Future<Output = Result<(), JobError>>,
) -> Result<(), JobError> {
    match time::timeout(timeout, AssertUnwindSafe(work).catch_unwind()).await {
        Ok(Ok(outcome)) => outcome,
        Ok(Err(panic)) => Err(error::from_panic(&*panic).into()),
        Err(_) => Err(anyhow!("timed out after {timeout:?}").into()),
    }
}

/// Saves how a job's attempt ended: completed, failed, or back in its queue to try again after a
/// backoff.
async fn save_outcome(db: &Pool, job: &ClaimedJob, outcome: Result<(), JobError>) -> AttemptEnd {
    let attempt = job.attempt;
    let end = attempt_end(attempt, job.max_attempts, outcome);
    // A retry waits `attempt⁴ + 15` seconds, plus up to 10% at random so that jobs that failed
    // together don't retry together. A job that's no longer this attempt's is left alone: after a
    // rescue, it belongs to the next attempt.
    let recorded = sqlx::query!(
        r#"
        UPDATE jobs
        SET state = $3,
            run_at = CASE WHEN $3 = 'available'::job_state
                THEN now() + make_interval(secs => (power(attempt, 4) + 15) * (1 + random() / 10))
                ELSE run_at
            END,
            finished_at = CASE WHEN $3 = 'available'::job_state THEN NULL ELSE now() END
        WHERE id = $1 AND attempt = $2 AND state = 'executing'
        "#,
        job.id as JobId,
        attempt,
        end.state() as JobState,
    )
    .with_operation("UPDATE", "jobs")
    .execute(db)
    .await;
    if let Err(error) = recorded {
        tracing::event!(
            name: "jobs.save_outcome.failed",
            Level::ERROR,
            exception.message = %format_args!("{error:#}"),
            "failed to save how the job ended",
        );
    }
    end
}

/// Returns how an attempt that ended this way ends for its job, and logs why it failed.
fn attempt_end(attempt: i16, max_attempts: i16, outcome: Result<(), JobError>) -> AttemptEnd {
    match outcome {
        Ok(()) => AttemptEnd::Completed,
        // The job's span holds its kind, ID and attempt
        Err(JobError::NonRetryable(error)) => {
            tracing::event!(
                name: "jobs.job.failed",
                Level::ERROR,
                exception.message = %format_args!("{error:#}"),
                "the job failed for good",
            );
            AttemptEnd::Failed
        }
        Err(JobError::Retryable(error)) if attempt < max_attempts => {
            tracing::event!(
                name: "jobs.attempt.failed",
                Level::WARN,
                exception.message = %format_args!("{error:#}"),
                "the job's attempt failed, and will retry",
            );
            AttemptEnd::Retry
        }
        Err(JobError::Retryable(error)) => {
            tracing::event!(
                name: "jobs.job.failed",
                Level::ERROR,
                exception.message = %format_args!("{error:#}"),
                "the job's last attempt failed",
            );
            AttemptEnd::Failed
        }
    }
}

/// The outcome of a job's attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AttemptEnd {
    Completed,
    /// Failed, with attempts left: the job waits for its next one
    Retry,
    /// Failed for good
    Failed,
}

impl AttemptEnd {
    /// Returns the state the job takes.
    fn state(self) -> JobState {
        match self {
            Self::Completed => JobState::Completed,
            Self::Retry => JobState::Available,
            Self::Failed => JobState::Failed,
        }
    }

    /// Returns the name the metrics give it.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Retry => "retry",
            Self::Failed => "failed",
        }
    }
}

/// Queues the due scheduled jobs every second, and runs the rest of the maintenance every minute,
/// starting now, until `shutdown` is cancelled.
async fn maintain(db: &Pool, shutdown: &CancellationToken) {
    let mut schedule_ticks = time::interval(SCHEDULE_INTERVAL);
    schedule_ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut maintenance_ticks = time::interval(MAINTENANCE_INTERVAL);
    maintenance_ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            () = shutdown.cancelled() => break,
            _ = schedule_ticks.tick() => {
                let queued = observability::without_export(schedules::enqueue_due(db)).await;
                if let Err(error) = queued {
                    tracing::event!(
                        name: "jobs.schedules.failed",
                        Level::ERROR,
                        exception.message = %format_args!("{error:#}"),
                        "failed to queue the due scheduled jobs",
                    );
                }
            }
            _ = maintenance_ticks.tick() => {
                if let Err(error) = run_maintenance(db).await {
                    tracing::event!(
                        name: "jobs.maintenance.failed",
                        Level::ERROR,
                        exception.message = %format_args!("{error:#}"),
                        "failed to maintain the jobs",
                    );
                }
            }
        }
    }
}

/// Rescues the jobs left running, deletes the old ones and records the waiting jobs in the
/// metrics.
async fn run_maintenance(db: &Pool) -> anyhow::Result<()> {
    rescue_jobs(db).await?;
    observability::without_export(delete_old_jobs(db)).await?;
    observability::without_export(super::observability::record_waiting(db)).await
}

/// Puts the jobs `executing` for longer than `RESCUE_AFTER` back in their queue, or fails those
/// with no attempts left.
async fn rescue_jobs(db: &Pool) -> anyhow::Result<()> {
    // Only the query: the logs below are exported
    let rescued = observability::without_export(
        sqlx::query!(
            r#"
        UPDATE jobs
        SET state = CASE WHEN attempt < max_attempts THEN 'available'::job_state ELSE 'failed' END,
            finished_at = CASE WHEN attempt < max_attempts THEN NULL ELSE now() END
        WHERE state = 'executing' AND attempted_at < now() - make_interval(secs => $1)
        RETURNING id, kind, attempt, state = 'available' AS "will_retry!"
        "#,
            RESCUE_AFTER.as_secs_f64(),
        )
        .with_operation("UPDATE", "jobs")
        .fetch_all(db),
    )
    .await
    .context("failed to rescue the jobs left running")?;
    // No job's span holds these logs, so they carry its fields themselves
    for job in rescued {
        let (kind, id, attempt) = (job.kind, job.id.0, job.attempt);
        if job.will_retry {
            tracing::event!(
                name: "jobs.job.rescued",
                Level::WARN,
                job.kind = %kind,
                job.id = %id,
                job.attempt = attempt,
                "the job's attempt never ended, and will retry",
            );
        } else {
            tracing::event!(
                name: "jobs.job.failed",
                Level::ERROR,
                job.kind = %kind,
                job.id = %id,
                job.attempt = attempt,
                "the job's last attempt never ended",
            );
        }
    }
    Ok(())
}

/// Deletes the jobs that finished more than `KEEP_FINISHED` ago.
async fn delete_old_jobs(db: &Pool) -> anyhow::Result<()> {
    sqlx::query!(
        r#"
        DELETE FROM jobs
        WHERE state IN ('completed', 'failed', 'cancelled')
            AND finished_at < now() - make_interval(secs => $1)
        "#,
        KEEP_FINISHED.as_secs_f64(),
    )
    .with_operation("DELETE", "jobs")
    .execute(db)
    .await
    .context("failed to delete the old jobs")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::future;

    use super::*;

    const TIMEOUT: Duration = Duration::from_mins(1);

    mod run_attempt {
        use super::*;

        #[tokio::test]
        async fn returns_how_the_work_ended() {
            let outcome = run_attempt(TIMEOUT, async {
                Err(JobError::NonRetryable(anyhow!("invalid arguments")))
            });

            assert!(matches!(outcome.await, Err(JobError::NonRetryable(_))));
        }

        #[tokio::test]
        async fn turns_a_panic_into_a_failed_attempt() {
            let outcome = run_attempt(TIMEOUT, async { panic!("the job broke") }).await;

            let Err(JobError::Retryable(error)) = outcome else {
                panic!("expected a failed attempt, got {outcome:?}");
            };
            assert_eq!(error.to_string(), "panicked: the job broke");
        }

        #[tokio::test]
        async fn turns_a_timeout_into_a_failed_attempt() {
            let outcome = run_attempt(Duration::from_millis(10), future::pending()).await;

            let Err(JobError::Retryable(error)) = outcome else {
                panic!("expected a failed attempt, got {outcome:?}");
            };
            assert_eq!(error.to_string(), "timed out after 10ms");
        }
    }

    mod attempt_end {
        use super::*;

        #[test]
        fn completes_a_job_that_succeeded() {
            assert_eq!(attempt_end(1, 3, Ok(())), AttemptEnd::Completed);
        }

        #[test]
        fn retries_a_failed_attempt_with_attempts_left() {
            let end = attempt_end(2, 3, Err(anyhow!("down").into()));

            assert_eq!(end, AttemptEnd::Retry);
        }

        #[test]
        fn fails_the_job_after_its_last_attempt() {
            let end = attempt_end(3, 3, Err(anyhow!("down").into()));

            assert_eq!(end, AttemptEnd::Failed);
        }

        #[test]
        fn fails_the_job_at_once_on_a_non_retryable_failure() {
            let failure = JobError::NonRetryable(anyhow!("never works"));

            assert_eq!(attempt_end(1, 3, Err(failure)), AttemptEnd::Failed);
        }
    }
}
