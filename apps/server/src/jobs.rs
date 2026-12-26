//! Background jobs: work the server runs outside requests, from a queue in the database.
//!
//! This module holds the runner's code. Each kind of job has its file in its domain's `jobs`
//! module, such as `domain::contents::jobs`: a struct with its arguments, whose `Job`
//! implementation sets its settings, its schedule if it recurs, and calls a function of the
//! domain. List it in `AnyJob` and the lines below it.
//!
//! A job runs at least once: a crash can make it run again, so every job must be safe to repeat.
//! The database stores its arguments as JSON until it runs, so change them in ways that still read
//! the stored ones, such as adding an `Option` field, or rewrite the queued jobs in a migration.
//! Pass IDs rather than whole records.

mod observability;
mod runner;
mod schedules;

use std::{collections::BTreeMap, time::Duration};

use anyhow::{Context, bail};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use sqlx::PgExecutor;
use uuid::Uuid;

pub use self::runner::{run, run_due_jobs_until_idle};
use crate::{
    AppContext,
    domain::{
        accounts::jobs::DeleteExpiredSessions,
        contents::jobs::RefreshContent,
        playback::jobs::{FindMarkers, MakeThumbnails},
        requests::jobs::{RefreshContentRequests, SubmitContentRequest},
        sources::jobs::{ImportMediaFiles, QueueMediaImports},
    },
};

/// Work that runs in the background: a struct with the job's arguments, which also sets its
/// settings.
pub trait Job: Serialize + DeserializeOwned {
    /// The name the database stores this kind of job under. Queued jobs keep it, so never change
    /// it.
    const KIND: &'static str;
    /// The queue the job runs in.
    const QUEUE: Queue = Queue::Default;
    /// The job's place in its queue, from 0, which runs first, to 9.
    const PRIORITY: i16 = 0;
    /// The number of times the job starts before it fails for good.
    const MAX_ATTEMPTS: i16 = 3;
    /// The time an attempt may take, after which it stops and counts as failed.
    ///
    /// The runner stops an attempt after 59 minutes at most, since a job still running after an
    /// hour counts as crashed and runs again. The timeout only stops a job at an `.await`, so
    /// blocking work, such as `spawn_blocking` or a child process, needs its own limit.
    const TIMEOUT: Duration = Duration::from_mins(10);
    /// The cron expression, in UTC, on which the server queues this job by itself with its default
    /// arguments, such as `0 3 * * SUN`, or `*/10 * * * * *` with seconds first. None for a job that
    /// only runs when something queues it.
    ///
    /// A run is skipped while a job of this kind waits, for its first attempt or a retry, or runs:
    /// the schedule then moves on to its next time.
    const SCHEDULE: Option<&'static str> = None;

    /// Does the job's work.
    fn run(self, context: &AppContext) -> impl Future<Output = Result<(), JobError>> + Send;
}

/// The reason a job didn't complete. A job with nothing left to do, such as when what it works on
/// is gone, completes instead.
#[derive(Debug, thiserror::Error)]
pub enum JobError {
    /// A failure that may go away, such as the database being down. The job runs again later,
    /// unless it has no attempts left.
    #[error(transparent)]
    Retryable(#[from] anyhow::Error),
    /// A failure that trying again won't fix, such as invalid arguments. The job ends failed at
    /// once.
    #[error(transparent)]
    NonRetryable(anyhow::Error),
}

/// A queue of jobs, which runs up to its limit of them at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum Queue {
    Default,
    /// The jobs that read whole videos, one at a time, so that they never slow the same disk at once
    Media,
}

impl Queue {
    const ALL: [Self; 2] = [Self::Default, Self::Media];

    /// Returns the number of the queue's jobs that run at once.
    const fn limit(self) -> usize {
        match self {
            Self::Default => 10,
            Self::Media => 1,
        }
    }

    /// Returns the queue's name, as the database stores it.
    const fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Media => "media",
        }
    }
}

/// The state of a job.
#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "job_state", rename_all = "snake_case")]
pub enum JobState {
    /// Waiting in its queue until its time comes, for its first attempt or a retry
    Available,
    Executing,
    Completed,
    /// Failed for good
    Failed,
    /// Cancelled with `cancel` before it ran
    Cancelled,
}

/// The unique ID of a job.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, sqlx::Type)]
#[sqlx(transparent)]
pub struct JobId(Uuid);

/// Every kind of job, to run a stored one.
#[derive(Debug)]
enum AnyJob {
    DeleteExpiredSessions(DeleteExpiredSessions),
    RefreshContent(RefreshContent),
    ImportMediaFiles(ImportMediaFiles),
    QueueMediaImports(QueueMediaImports),
    SubmitContentRequest(SubmitContentRequest),
    RefreshContentRequests(RefreshContentRequests),
    MakeThumbnails(MakeThumbnails),
    FindMarkers(FindMarkers),
}

impl AnyJob {
    /// Reads a stored job from its kind and arguments.
    fn from_row(kind: &str, args: Value) -> anyhow::Result<Self> {
        Ok(match kind {
            DeleteExpiredSessions::KIND => {
                Self::DeleteExpiredSessions(serde_json::from_value(args)?)
            }
            RefreshContent::KIND => Self::RefreshContent(serde_json::from_value(args)?),
            ImportMediaFiles::KIND => Self::ImportMediaFiles(serde_json::from_value(args)?),
            QueueMediaImports::KIND => Self::QueueMediaImports(serde_json::from_value(args)?),
            SubmitContentRequest::KIND => Self::SubmitContentRequest(serde_json::from_value(args)?),
            RefreshContentRequests::KIND => {
                Self::RefreshContentRequests(serde_json::from_value(args)?)
            }
            MakeThumbnails::KIND => Self::MakeThumbnails(serde_json::from_value(args)?),
            FindMarkers::KIND => Self::FindMarkers(serde_json::from_value(args)?),
            _ => bail!("unknown kind of job: {kind}"),
        })
    }

    fn timeout(&self) -> Duration {
        match self {
            Self::DeleteExpiredSessions(_) => DeleteExpiredSessions::TIMEOUT,
            Self::RefreshContent(_) => RefreshContent::TIMEOUT,
            Self::ImportMediaFiles(_) => ImportMediaFiles::TIMEOUT,
            Self::QueueMediaImports(_) => QueueMediaImports::TIMEOUT,
            Self::SubmitContentRequest(_) => SubmitContentRequest::TIMEOUT,
            Self::RefreshContentRequests(_) => RefreshContentRequests::TIMEOUT,
            Self::MakeThumbnails(_) => MakeThumbnails::TIMEOUT,
            Self::FindMarkers(_) => FindMarkers::TIMEOUT,
        }
    }

    /// Does the job's work, on the heap: every kind's future would otherwise take as much room as
    /// the largest, such as the Contents a refresh or an import fetches.
    async fn run(self, context: &AppContext) -> Result<(), JobError> {
        match self {
            Self::DeleteExpiredSessions(job) => Box::pin(job.run(context)).await,
            Self::RefreshContent(job) => Box::pin(job.run(context)).await,
            Self::ImportMediaFiles(job) => Box::pin(job.run(context)).await,
            Self::QueueMediaImports(job) => Box::pin(job.run(context)).await,
            Self::SubmitContentRequest(job) => Box::pin(job.run(context)).await,
            Self::RefreshContentRequests(job) => Box::pin(job.run(context)).await,
            Self::MakeThumbnails(job) => Box::pin(job.run(context)).await,
            Self::FindMarkers(job) => Box::pin(job.run(context)).await,
        }
    }
}

/// Returns the cron expression of each kind with a `SCHEDULE`, with the job to queue on it, by
/// kind. List each such kind here.
fn schedules() -> serde_json::Result<BTreeMap<&'static str, (&'static str, NewJob)>> {
    [
        scheduled::<DeleteExpiredSessions>(),
        scheduled::<QueueMediaImports>(),
        scheduled::<RefreshContentRequests>(),
        scheduled::<MakeThumbnails>(),
        scheduled::<FindMarkers>(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn scheduled<J: Job + Default>()
-> Option<serde_json::Result<(&'static str, (&'static str, NewJob))>> {
    let cron = J::SCHEDULE?;
    Some(NewJob::of(&J::default()).map(|job| (J::KIND, (cron, job))))
}

/// A job to insert in the queue: its kind, its arguments and its settings.
#[derive(Debug)]
struct NewJob {
    kind: &'static str,
    args: Value,
    queue: Queue,
    priority: i16,
    max_attempts: i16,
}

impl NewJob {
    fn of<J: Job>(job: &J) -> serde_json::Result<Self> {
        Ok(Self {
            kind: J::KIND,
            args: serde_json::to_value(job)?,
            queue: J::QUEUE,
            priority: J::PRIORITY,
            max_attempts: J::MAX_ATTEMPTS,
        })
    }

    async fn insert(self, db: impl PgExecutor<'_>) -> anyhow::Result<JobId> {
        let id = sqlx::query_scalar!(
            r#"
            INSERT INTO jobs (queue, kind, args, priority, max_attempts)
            VALUES ($1, $2, $3, $4, $5)
            RETURNING id
            "#,
            self.queue as Queue,
            self.kind,
            self.args,
            self.priority,
            self.max_attempts,
        )
        .fetch_one(db)
        .await
        .with_context(|| format!("failed to queue a {} job", self.kind))?;
        Ok(id)
    }

    /// Inserts the job, unless a job of its kind waits, for its first attempt or a retry, or runs.
    /// Returns the ID of the job it inserted.
    async fn insert_unless_unfinished(
        self,
        db: impl PgExecutor<'_>,
    ) -> anyhow::Result<Option<JobId>> {
        // Each state in its own condition, so that the query reads the partial indexes of available
        // and running jobs, not the finished ones
        sqlx::query_scalar!(
            r#"
            INSERT INTO jobs (queue, kind, args, priority, max_attempts)
            SELECT $1, $2, $3, $4, $5
            WHERE NOT EXISTS (
                SELECT FROM jobs
                WHERE kind = $2 AND (state = 'available' OR state = 'executing')
            )
            RETURNING id
            "#,
            self.queue as Queue,
            self.kind,
            self.args,
            self.priority,
            self.max_attempts,
        )
        .fetch_optional(db)
        .await
        .with_context(|| format!("failed to queue a {} job", self.kind))
    }
}

/// A job the runner claimed, which is `executing` from then on.
struct ClaimedJob {
    id: JobId,
    kind: String,
    queue: Queue,
    args: Value,
    attempt: i16,
    max_attempts: i16,
}

/// Queues the job to run as soon as its queue has room. In a transaction, the job is only queued
/// if the transaction commits.
pub async fn enqueue<J: Job>(db: impl PgExecutor<'_>, job: J) -> anyhow::Result<JobId> {
    let new_job = NewJob::of(&job).context("failed to serialize a job")?;
    new_job.insert(db).await
}

/// Queues the job as `enqueue` does, unless a job of its kind waits, for its first attempt or a
/// retry, or runs. Returns the ID of the job it queued. Two calls at once can both queue theirs.
pub async fn enqueue_unless_unfinished<J: Job>(
    db: impl PgExecutor<'_>,
    job: J,
) -> anyhow::Result<Option<JobId>> {
    let new_job = NewJob::of(&job).context("failed to serialize a job")?;
    new_job.insert_unless_unfinished(db).await
}

/// Cancels the job if it's waiting in its queue, for its first attempt or a retry, and returns
/// whether it did. A running job goes on, and a finished or missing job stays as it is.
pub async fn cancel(db: impl PgExecutor<'_>, id: JobId) -> anyhow::Result<bool> {
    let cancelled = sqlx::query!(
        r#"
        UPDATE jobs SET state = 'cancelled', finished_at = now()
        WHERE id = $1 AND state = 'available'
        "#,
        id as JobId,
    )
    .execute(db)
    .await
    .context("failed to cancel a job")?;
    Ok(cancelled.rows_affected() == 1)
}
