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
        anyhow::ensure!(
            is_settled(stamp),
            "the file changed less than 5 minutes ago, so it may still be copying"
        );
        anyhow::ensure!(
            !self.failed_recently(video.full_path(), stamp),
            "reading the whole file failed less than 24 hours ago"
        );

        let Some(result) = self.shutdown.run_until_cancelled(video.read_whole()).await else {
            anyhow::bail!("the server is stopping");
        };

        // The disk can go offline while ffprobe reads, which says nothing of the file
        if result.is_err() && tokio::fs::File::open(video.full_path()).await.is_ok() {
            self.remember_failure(video.full_path(), *stamp);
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
    use std::{fs, fs::File, process::Command};

    use jiff::SignedDuration;
    use tempfile::TempDir;
    use tokio::time;

    use super::*;
    use crate::domain::library::tracks::{self, VideoReading, test_videos};

    /// A video without an index, in a folder of its own.
    struct TestVideo {
        _folder: TempDir,
        path: PathBuf,
        bytes: Vec<u8>,
        unindexed: UnindexedVideo,
    }

    impl TestVideo {
        async fn write() -> Self {
            let folder = TempDir::new().unwrap();
            let path = test_videos::write_to_a_pipe(folder.path(), "recorded.mkv", 2);
            let bytes = fs::read(&path).unwrap();
            let reading = tracks::read_video(&path).await.unwrap();
            let VideoReading::NeedsWholeRead(unindexed) = reading else {
                panic!("a recorded file has no index");
            };
            Self {
                _folder: folder,
                path,
                bytes,
                unindexed,
            }
        }

        /// Makes reads of the file fail.
        fn damage(&self) {
            fs::write(&self.path, "not a video").unwrap();
        }

        fn repair(&self) {
            fs::write(&self.path, &self.bytes).unwrap();
        }
    }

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

    #[test]
    fn counts_a_file_as_settled_5_minutes_after_its_last_change_or_when_its_date_is_wrong() {
        assert!(!is_settled(&stamp_of_age(SignedDuration::from_mins(4))));
        assert!(is_settled(&stamp_of_age(SignedDuration::from_mins(5))));
        assert!(is_settled(&stamp_of_age(SignedDuration::from_hours(-1))));
    }

    #[tokio::test]
    async fn reads_a_file_that_failed_again_once_it_changes_or_a_day_passes() {
        let video = TestVideo::write().await;
        let whole_reads = whole_reads();
        let stamp = stamp_of_age(SignedDuration::from_hours(1));
        video.damage();
        whole_reads
            .read(&video.unindexed, &stamp)
            .await
            .unwrap_err();
        // Reading it would now work, so only the memory of the failure stops it
        video.repair();

        let error = whole_reads
            .read(&video.unindexed, &stamp)
            .await
            .unwrap_err();
        assert!(error.to_string().contains("24 hours"), "{error:#}");

        let changed = stamp_of_age(SignedDuration::from_hours(2));
        whole_reads.read(&video.unindexed, &changed).await.unwrap();

        // Paused only for the jump, as a paused clock would run out ffprobe's time
        time::pause();
        time::advance(RETRY_AFTER).await;
        time::resume();
        whole_reads.read(&video.unindexed, &stamp).await.unwrap();
    }

    #[tokio::test]
    async fn tries_a_file_that_didnt_open_again_at_once() {
        let video = TestVideo::write().await;
        let whole_reads = whole_reads();
        let stamp = stamp_of_age(SignedDuration::from_hours(1));
        fs::remove_file(&video.path).unwrap();
        whole_reads
            .read(&video.unindexed, &stamp)
            .await
            .unwrap_err();
        video.repair();

        whole_reads.read(&video.unindexed, &stamp).await.unwrap();
    }

    /// Returns whether an ffprobe reads the file.
    fn is_read(path: &Path) -> bool {
        Command::new("pgrep")
            .arg("-f")
            .arg(path)
            .output()
            .unwrap()
            .status
            .success()
    }

    #[tokio::test]
    async fn stops_ffprobe_and_remembers_no_failure_when_the_server_stops() {
        let video = TestVideo::write().await;
        let shutdown = CancellationToken::new();
        let whole_reads = WholeReads::new(shutdown.clone());
        let stamp = stamp_of_age(SignedDuration::from_hours(1));
        // A pipe that says nothing, which ffprobe goes on reading while it's held open
        fs::remove_file(&video.path).unwrap();
        let made = Command::new("mkfifo").arg(&video.path).status().unwrap();
        assert!(made.success());
        let _pipe = File::options()
            .read(true)
            .write(true)
            .open(&video.path)
            .unwrap();

        let stop_once_it_reads = async {
            while !is_read(&video.path) {
                time::sleep(Duration::from_millis(10)).await;
            }
            shutdown.cancel();
        };
        let (result, ()) = tokio::join!(
            whole_reads.read(&video.unindexed, &stamp),
            stop_once_it_reads
        );

        assert!(result.unwrap_err().to_string().contains("stopping"));
        assert!(whole_reads.failed().is_empty());
        time::timeout(Duration::from_secs(10), async {
            while is_read(&video.path) {
                time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("ffprobe ends with the server");
    }
}
