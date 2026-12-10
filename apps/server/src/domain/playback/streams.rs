//! The streams of the Media Files being played: their media playlists, and the segments that
//! ffmpeg runs make in the cache folder.
//!
//! The cache folder is the state. A segment is ready when its file is in its stream's folder, so a
//! restarted server serves what the last one made, and anything missing is made again:
//!
//! ```text
//! {CACHE_DIR}/streams/
//! ├── runs/{run}/                              what the runs write; deleted at every start
//! └── v{format}/{media_file}/
//!     ├── video/{video_track}/{quality}/       init.mp4 and {n}.m4s
//!     └── audio/{audio_track}/                 init.mp4 and {n}.m4s
//! ```

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};

use anyhow::Context;
use tokio::{sync::Mutex, time};
use tokio_util::sync::CancellationToken;
use tracing::Level;

use super::{
    StreamError, StreamFile,
    runs::FORMAT_VERSION,
    store,
    stream::{Stream, StreamRuns, StreamSource},
    stream_path::StreamPath,
};
use crate::{db::Pool, domain::library::media_files::MediaFileId};

/// How long a segment stays in the cache folder after it's made
const SEGMENT_LIFETIME: Duration = Duration::from_mins(30);

/// How often the server deletes the segments that have outlived it
const CLEANUP_INTERVAL: Duration = Duration::from_secs(60);

/// The streams of the Media Files being played. It holds the database pool, and deletes old
/// segments every minute itself: the cache folder belongs to this server, not to the database, so
/// its cleanup is no job.
#[derive(Clone, Debug)]
pub struct Streams(Arc<StreamsState>);

#[derive(Debug)]
struct StreamsState {
    db: Pool,
    /// Where the streams are, `{CACHE_DIR}/streams`
    folder: PathBuf,
    /// The runs of each stream, by its folder, while its Media File plays
    runs: Mutex<HashMap<PathBuf, Arc<StreamRuns>>>,
    /// Stops the runs and the cleanup when the server stops
    shutdown: CancellationToken,
}

impl Streams {
    /// Opens the streams in the cache folder, deletes what runs left there, and starts deleting old
    /// segments every minute.
    pub fn start_in_cache_folder(db: Pool, cache_folder: &Path) -> anyhow::Result<Self> {
        let folder = cache_folder.join("streams");
        fs::create_dir_all(folder.join("runs"))
            .with_context(|| format!("failed to make the cache folder {}", folder.display()))?;
        delete_stale_folders(&folder)?;

        let streams = Self(Arc::new(StreamsState {
            db,
            folder,
            runs: Mutex::default(),
            shutdown: CancellationToken::new(),
        }));
        streams.clone().delete_old_segments_every_minute();
        Ok(streams)
    }

    /// Returns a file that every viewer of the Media File shares: a media playlist, a header or a
    /// segment, made first when no run has made it.
    ///
    /// Every URL the playlists write carries the stream token, which the player sends back.
    pub async fn get_shared_file(
        &self,
        media_file_id: MediaFileId,
        path: &str,
        stream_token: &str,
    ) -> Result<StreamFile, StreamError> {
        let path = StreamPath::parse(path).ok_or(StreamError::NotFound)?;
        let stream = self.stream(media_file_id, path).await?;
        stream.get_or_make(path.file, stream_token).await
    }

    /// Stops the runs, as the server stops.
    pub async fn stop_runs(&self) {
        self.0.shutdown.cancel();
        self.0.runs.lock().await.clear();
    }

    /// Returns the stream of the path, with what it's made from and the runs already making its
    /// segments.
    async fn stream(
        &self,
        media_file_id: MediaFileId,
        path: StreamPath,
    ) -> Result<Stream, StreamError> {
        let video = store::read_media_file_video(&self.0.db, media_file_id)
            .await?
            .ok_or(StreamError::NotFound)?;
        let source = StreamSource::of(&video, path.stream).ok_or(StreamError::NotFound)?;

        let folder = self
            .0
            .folder
            .join(format!("v{FORMAT_VERSION}"))
            .join(media_file_id.to_string())
            .join(path.stream.segments_path());
        let runs = Arc::clone(
            self.0
                .runs
                .lock()
                .await
                .entry(folder.clone())
                .or_default(),
        );

        Ok(Stream {
            id: path.stream,
            source,
            folder,
            runs_folder: self.0.folder.join("runs"),
            runs,
            shutdown: self.0.shutdown.clone(),
        })
    }

    /// Deletes the segments made over 30 minutes ago, every minute, until the server stops.
    fn delete_old_segments_every_minute(self) {
        tokio::spawn(async move {
            let mut every_minute = time::interval(CLEANUP_INTERVAL);
            loop {
                tokio::select! {
                    () = self.0.shutdown.cancelled() => return,
                    _ = every_minute.tick() => (),
                }

                let folder = self.0.folder.clone();
                let deleted =
                    tokio::task::spawn_blocking(move || delete_old_segments(&folder)).await;
                if let Ok(Err(error)) = deleted {
                    tracing::event!(
                        name: "playback.cache.cleanup_failed",
                        Level::WARN,
                        error = format!("{error:#}"),
                        "failed to delete the segments made over 30 minutes ago",
                    );
                }
                self.forget_streams_without_runs().await;
            }
        });
    }

    /// Forgets the streams whose runs all ended, so that the server only remembers what's playing.
    async fn forget_streams_without_runs(&self) {
        let mut streams = self.0.runs.lock().await;
        let mut going = HashMap::with_capacity(streams.len());
        for (folder, runs) in streams.drain() {
            if runs.is_running().await {
                going.insert(folder, runs);
            }
        }
        *streams = going;
    }
}

/// Deletes what the last server left: the runs' folders, and the segments of older formats, which
/// this one doesn't serve.
fn delete_stale_folders(folder: &Path) -> anyhow::Result<()> {
    let runs = folder.join("runs");
    fs::remove_dir_all(&runs)
        .with_context(|| format!("failed to empty {}", runs.display()))?;
    fs::create_dir_all(&runs)
        .with_context(|| format!("failed to make {}", runs.display()))?;

    let current = format!("v{FORMAT_VERSION}");
    for entry in fs::read_dir(folder).with_context(|| format!("failed to read {}", folder.display()))? {
        let entry = entry.context("failed to read the cache folder")?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('v') && name != current {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
    Ok(())
}

/// Deletes the segments made over 30 minutes ago, and the folders they leave empty.
fn delete_old_segments(folder: &Path) -> anyhow::Result<()> {
    let versions = folder.join(format!("v{FORMAT_VERSION}"));
    if !versions.exists() {
        return Ok(());
    }
    delete_old_files(&versions)?;
    Ok(())
}

/// Deletes the files of the folder and its subfolders made over 30 minutes ago, then the
/// subfolders left empty. Returns whether the folder is now empty.
fn delete_old_files(folder: &Path) -> anyhow::Result<bool> {
    let mut is_empty = true;
    for entry in fs::read_dir(folder).with_context(|| format!("failed to read {}", folder.display()))? {
        let entry = entry.context("failed to read a folder of the cache")?;
        let path = entry.path();
        let metadata = entry.metadata().context("failed to read a file of the cache")?;

        if metadata.is_dir() {
            if delete_old_files(&path)? && fs::remove_dir(&path).is_ok() {
                continue;
            }
            is_empty = false;
            continue;
        }

        let made_at = metadata.modified().unwrap_or_else(|_| SystemTime::now());
        let is_old = made_at.elapsed().is_ok_and(|age| age > SEGMENT_LIFETIME);
        if !is_old || fs::remove_file(&path).is_err() {
            is_empty = false;
        }
    }
    Ok(is_empty)
}
