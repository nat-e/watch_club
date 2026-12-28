//! Which videos an import may read whole now, when their file has no index. Such a read goes through
//! gigabytes, so one that would fail, or give half a video, isn't worth starting.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use jiff::Timestamp;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use super::disk::FileStamp;
use crate::domain::library::tracks::{UnindexedVideo, VideoContents};

/// How long after its last change a file counts as whole, rather than as still being copied
const SETTLED_AFTER: Duration = Duration::from_mins(5);

/// How long a file that couldn't be read waits before it's read again
const RETRY_AFTER: Duration = Duration::from_hours(24);

/// The whole reads of videos, which it stops with the server, and those that failed.
///
/// It keeps the failures in memory, as they're rare: a restart only costs one more read of each.
#[derive(Clone, Debug)]
pub struct WholeReads {
    /// By the file's path on the server
    failed: Arc<Mutex<HashMap<PathBuf, FailedRead>>>,
    shutdown: CancellationToken,
}

/// A read that failed, and the file as it was then.
#[derive(Debug)]
struct FailedRead {
    stamp: FileStamp,
    failed_at: Instant,
}

impl WholeReads {
    /// The whole reads of a server, which end when `shutdown` is cancelled.
    pub fn new(shutdown: CancellationToken) -> Self {
        Self {
            failed: Arc::default(),
            shutdown,
        }
    }

    /// Reads the video whole, or fails with why it's left for a later import: its file, which has
    /// this stamp, changed less than 5 minutes ago, its last read failed less than 24 hours ago, the
    /// server is stopping, or this read failed.
    #[tracing::instrument(name = "library.video.read_whole", skip_all)]
    pub(super) async fn read(
        &self,
        video: &UnindexedVideo,
        stamp: &FileStamp,
    ) -> anyhow::Result<VideoContents> {
        self.run(video.full_path(), stamp, video.read_whole()).await
    }

    /// Runs this read of the file at the path, unless it's left for a later import, as `read` says.
    async fn run<T>(
        &self,
        full_path: &Path,
        stamp: &FileStamp,
        read: impl Future<Output = anyhow::Result<T>>,
    ) -> anyhow::Result<T> {
        anyhow::ensure!(
            is_settled(stamp),
            "the file changed less than 5 minutes ago, so it may still be copying"
        );
        anyhow::ensure!(
            !self.failed_recently(full_path, stamp),
            "reading the whole file failed less than 24 hours ago"
        );

        let Some(result) = self.shutdown.run_until_cancelled(read).await else {
            anyhow::bail!("the server is stopping");
        };

        // The disk can go offline while ffprobe reads, which says nothing of the file
        if result.is_err() && tokio::fs::File::open(full_path).await.is_ok() {
            self.remember_failure(full_path, *stamp);
        }
        result
    }

    /// Returns whether reading this same file failed less than 24 hours ago.
    fn failed_recently(&self, path: &Path, stamp: &FileStamp) -> bool {
        self.failed()
            .get(path)
            .is_some_and(|failure| failure.stamp == *stamp && !failure.is_expired())
    }

    /// Remembers that reading the file failed now, and forgets the failures older than a day.
    fn remember_failure(&self, path: &Path, stamp: FileStamp) {
        let failure = FailedRead {
            stamp,
            failed_at: Instant::now(),
        };
        let mut failed = self.failed();
        failed.retain(|_, failure| !failure.is_expired());
        failed.insert(path.to_owned(), failure);
    }

    /// Returns the reads that failed. Each change is a single one, so a poisoned lock goes on
    /// serving.
    fn failed(&self) -> MutexGuard<'_, HashMap<PathBuf, FailedRead>> {
        self.failed.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl FailedRead {
    fn is_expired(&self) -> bool {
        self.failed_at.elapsed() >= RETRY_AFTER
    }
}

/// Returns whether the file last changed at least 5 minutes ago. One dated in the future does too:
/// its date says nothing, and would otherwise keep it out until then.
fn is_settled(stamp: &FileStamp) -> bool {
    let age = Timestamp::now().duration_since(stamp.modified_at);
    age.is_negative() || age.unsigned_abs() >= SETTLED_AFTER
}

#[cfg(test)]
mod tests {
    use std::future::{self, Ready};

    use jiff::SignedDuration;
    use tempfile::NamedTempFile;
    use tokio::time;

    use super::*;

    /// Returns the stamp of a file that changed this long ago.
    fn stamp_of_age(age: SignedDuration) -> FileStamp {
        let modified_at = Timestamp::now() - age;
        FileStamp {
            size: 1_000,
            modified_at,
            changed_at: modified_at,
        }
    }

    fn whole_reads() -> WholeReads {
        WholeReads::new(CancellationToken::new())
    }

    /// A read that works.
    fn working_read() -> Ready<anyhow::Result<()>> {
        future::ready(Ok(()))
    }

    /// A read that fails, as one of a damaged file does.
    fn failing_read() -> Ready<anyhow::Result<()>> {
        future::ready(Err(anyhow::anyhow!("the file is damaged")))
    }

    #[tokio::test]
    async fn reads_a_file_only_once_it_settled() {
        let file = NamedTempFile::new().unwrap();
        let whole_reads = whole_reads();
        let read = async |age| {
            let stamp = stamp_of_age(age);
            whole_reads.run(file.path(), &stamp, working_read()).await
        };

        let error = read(SignedDuration::from_mins(4)).await.unwrap_err();
        assert!(error.to_string().contains("copying"), "{error:#}");
        read(SignedDuration::from_mins(5)).await.unwrap();
        // Dated in the future, which says nothing
        read(SignedDuration::from_hours(-1)).await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn reads_a_file_that_failed_again_once_it_changes_or_a_day_passes() {
        let file = NamedTempFile::new().unwrap();
        let whole_reads = whole_reads();
        let stamp = stamp_of_age(SignedDuration::from_hours(1));
        let changed = stamp_of_age(SignedDuration::from_hours(2));
        let read = async |stamp| whole_reads.run(file.path(), stamp, working_read()).await;
        whole_reads
            .run(file.path(), &stamp, failing_read())
            .await
            .unwrap_err();

        let error = read(&stamp).await.unwrap_err();
        assert!(error.to_string().contains("24 hours"), "{error:#}");
        read(&changed).await.unwrap();

        time::advance(RETRY_AFTER).await;
        read(&stamp).await.unwrap();
    }

    #[tokio::test]
    async fn tries_a_file_that_didnt_open_again_at_once() {
        let file = NamedTempFile::new().unwrap();
        let path = file.path().to_owned();
        let whole_reads = whole_reads();
        let stamp = stamp_of_age(SignedDuration::from_hours(1));
        file.close().unwrap();
        whole_reads
            .run(&path, &stamp, failing_read())
            .await
            .unwrap_err();

        whole_reads
            .run(&path, &stamp, working_read())
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn stops_the_read_and_remembers_no_failure_when_the_server_stops() {
        let file = NamedTempFile::new().unwrap();
        let shutdown = CancellationToken::new();
        let whole_reads = WholeReads::new(shutdown.clone());
        let stamp = stamp_of_age(SignedDuration::from_hours(1));
        let endless_read = future::pending::<anyhow::Result<()>>();

        // In this order, so that the server stops once the read started
        let (result, ()) = tokio::join!(
            biased;
            whole_reads.run(file.path(), &stamp, endless_read),
            async { shutdown.cancel() }
        );

        assert!(result.unwrap_err().to_string().contains("stopping"));
        assert!(whole_reads.failed().is_empty());
    }
}
