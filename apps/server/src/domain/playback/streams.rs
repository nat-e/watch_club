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
//!     ├── audio/{audio_track}/                 init.mp4 and {n}.m4s
//!     └── subtitles/{text_track}/              {n}.vtt
//! ```

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
    time::{Duration, SystemTime},
};

use anyhow::Context;
use tokio::time::{self, MissedTickBehavior};
use tokio_util::sync::{CancellationToken, DropGuard};
use tracing::Level;

use super::{
    StreamError, StreamFile,
    runs::FollowedRuns,
    stream::PlayingStream,
    stream_path::{self, StreamId, StreamPath},
};
use crate::{
    db::Pool,
    domain::{
        accounts::users::UserId,
        library::media_files::{self, MediaFileId},
    },
};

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
    /// Each stream being played, while its Media File plays: what it's made from and the runs
    /// making its segments
    playing: Mutex<HashMap<(MediaFileId, StreamId), Arc<PlayingStream>>>,
    /// The runs that the viewers of all these streams need now
    followed_runs: FollowedRuns,
    /// Stops the runs and the cleanup when the server stops or these `Streams` are dropped
    shutdown: DropGuard,
}

impl Streams {
    /// The streams of the Media Files played from this cache folder, which the runs fill as
    /// players ask for their files. It touches no folder until then.
    pub fn in_cache_folder(db: Pool, cache_folder: &Path) -> Self {
        Self::new(db, cache_folder, CancellationToken::new())
    }

    /// The streams of the server that owns the cache folder: it deletes what the last one's runs
    /// left there, and deletes old segments every minute until `shutdown` is cancelled or every
    /// handle is dropped.
    ///
    /// Only the server opens the folder this way, so another program that shares it, such as the
    /// seed, leaves a playing server's runs alone.
    pub async fn start_in_cache_folder(
        db: Pool,
        cache_folder: &Path,
        shutdown: CancellationToken,
    ) -> anyhow::Result<Self> {
        let streams = Self::new(db, cache_folder, shutdown.child_token());

        // Making the folder and emptying it are disk work, which would hold up the runtime
        let opened = streams.0.folder.clone();
        tokio::task::spawn_blocking(move || {
            fs::create_dir_all(&opened)
                .with_context(|| format!("failed to make the cache folder {}", opened.display()))?;
            delete_stale_folders(&opened)
        })
        .await
        .context("the cache folder's cleanup panicked")??;

        delete_old_segments_every_minute(&streams.0);
        Ok(streams)
    }

    fn new(db: Pool, cache_folder: &Path, shutdown: CancellationToken) -> Self {
        Self(Arc::new(StreamsState {
            db,
            folder: cache_folder.join("streams"),
            playing: Mutex::default(),
            followed_runs: FollowedRuns::default(),
            shutdown: shutdown.drop_guard(),
        }))
    }

    /// Returns a file that every viewer of the Media File shares: a media playlist, a header or a
    /// segment, made first when no run has made it.
    ///
    /// The segments that the `viewer` asks for say where they are: the runs that made what they
    /// left stop, unless somebody else needs them.
    ///
    /// Every URL the playlists write carries the stream token, which the player sends back.
    #[tracing::instrument(
        skip_all,
        fields(
            media_file.id = %media_file_id,
            playback.stream.kind = tracing::field::Empty,
        ),
    )]
    pub async fn get_shared_file(
        &self,
        media_file_id: MediaFileId,
        path: &str,
        stream_token: &str,
        viewer: UserId,
    ) -> Result<StreamFile, StreamError> {
        let path = StreamPath::parse(path).ok_or(StreamError::NotFound)?;
        let stream = self.playing_stream(media_file_id, path.stream).await?;
        tracing::Span::current().record("playback.stream.kind", stream.kind().name());

        stream.get_or_make(path.file, stream_token, viewer).await
    }

    /// Returns what the server knows of the stream, reading its Media File's video the first time:
    /// where the file is, which track to read and where it's cut.
    ///
    /// It holds it while the Media File plays, rather than reading the file's row, Keyframes and
    /// tracks again for every segment. An import that changes the file gives its tracks new IDs,
    /// so its streams are new too, and the cleanup forgets the old ones.
    async fn playing_stream(
        &self,
        media_file_id: MediaFileId,
        id: StreamId,
    ) -> Result<Arc<PlayingStream>, StreamError> {
        if let Some(playing) = self.0.playing().get(&(media_file_id, id)) {
            return Ok(Arc::clone(playing));
        }

        let video = media_files::get_video(&self.0.db, media_file_id)
            .await?
            .ok_or(StreamError::NotFound)?;
        let opened = PlayingStream::open(
            &video,
            media_file_id,
            id,
            &self.0.folder,
            self.0.followed_runs.clone(),
            self.0.shutdown.token().clone(),
        )
        .ok_or(StreamError::NotFound)?;

        // Two requests for a stream nobody was playing both open it, and either will do
        let playing = self
            .0
            .playing()
            .entry((media_file_id, id))
            .or_insert_with(|| Arc::new(opened))
            .clone();
        Ok(playing)
    }
}

impl StreamsState {
    /// Returns the streams being played. A panicking request leaves them whole, as they only hold
    /// what the database and the runs say, so a poisoned lock goes on serving.
    fn playing(&self) -> MutexGuard<'_, HashMap<(MediaFileId, StreamId), Arc<PlayingStream>>> {
        self.playing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Deletes the segments of the format this server serves made over 30 minutes ago.
    async fn delete_old_segments_now(&self) -> anyhow::Result<()> {
        // Reading the cache folder is disk work, which would hold up the runtime
        let folder = self.folder.join(stream_path::format_folder_name());
        tokio::task::spawn_blocking(move || delete_old_segments(&folder))
            .await
            .context("the cache folder's cleanup panicked")??;
        Ok(())
    }

    /// Forgets the runs that ended, and the streams that no run or request uses, so that the server
    /// only remembers what's playing.
    fn forget_ended_runs(&self) {
        self.followed_runs.forget_ended();
        // A request that holds a stream may be about to start a run, which the next ones have to
        // find. That's checked first: otherwise, a request could start a run and end between both
        // checks, and the server would forget the stream while its run goes on
        self.playing()
            .retain(|_, playing| Arc::get_mut(playing).is_none_or(|playing| playing.is_running()));
    }
}

/// Deletes the segments made over 30 minutes ago, every minute, until the server stops or every
/// handle to these streams is dropped.
fn delete_old_segments_every_minute(state: &Arc<StreamsState>) {
    let shutdown = state.shutdown.token().clone();
    let state: Weak<StreamsState> = Arc::downgrade(state);
    tokio::spawn(async move {
        let mut every_minute = time::interval(CLEANUP_INTERVAL);
        // A cleanup that took longer than a minute doesn't start the next one at once
        every_minute.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                () = shutdown.cancelled() => return,
                _ = every_minute.tick() => (),
            }
            let Some(state) = state.upgrade() else {
                return;
            };

            if let Err(error) = state.delete_old_segments_now().await {
                tracing::event!(
                    name: "playback.cache.cleanup_failed",
                    Level::WARN,
                    exception.message = %format_args!("{error:#}"),
                    "failed to delete the segments made over 30 minutes ago",
                );
            }
            state.forget_ended_runs();
        }
    });
}

/// Deletes what the last server left: the runs' folders, and the segments of older formats, which
/// this one doesn't serve.
fn delete_stale_folders(folder: &Path) -> anyhow::Result<()> {
    let runs = stream_path::runs_folder(folder);
    let _ = fs::remove_dir_all(&runs);
    fs::create_dir_all(&runs).with_context(|| format!("failed to make {}", runs.display()))?;

    let current = stream_path::format_folder_name();
    for entry in
        fs::read_dir(folder).with_context(|| format!("failed to read {}", folder.display()))?
    {
        let entry = entry.context("failed to read the cache folder")?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('v') && name != current {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
    Ok(())
}

/// Deletes the segments of a stream folder made over 30 minutes ago, and the folders left empty.
/// A folder that isn't there is nothing to do: no segment is made until a player asks for one.
fn delete_old_segments(folder: &Path) -> anyhow::Result<()> {
    if !folder.exists() {
        return Ok(());
    }

    delete_old_files(folder)?;
    Ok(())
}

/// Deletes the files of the folder and its subfolders made over 30 minutes ago, then the
/// subfolders left empty. Returns whether the folder is now empty.
fn delete_old_files(folder: &Path) -> anyhow::Result<bool> {
    let mut is_empty = true;
    for entry in
        fs::read_dir(folder).with_context(|| format!("failed to read {}", folder.display()))?
    {
        let entry = entry.context("failed to read a folder of the cache")?;
        let path = entry.path();
        let metadata = entry
            .metadata()
            .context("failed to read a file of the cache")?;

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

#[cfg(test)]
mod tests {
    use sqlx::postgres::PgPoolOptions;

    use super::*;

    fn unused_pool() -> Pool {
        let pool = PgPoolOptions::new()
            .connect_lazy("postgres://localhost/unused")
            .unwrap();
        crate::db::instrument(pool)
    }

    #[tokio::test]
    async fn dropping_streams_stops_its_cleanup_task_without_cancelling_the_parent() {
        let cache = tempfile::tempdir().unwrap();
        let parent_shutdown = CancellationToken::new();
        let streams =
            Streams::start_in_cache_folder(unused_pool(), cache.path(), parent_shutdown.clone())
                .await
                .unwrap();
        let child_shutdown = streams.0.shutdown.token().clone();
        let state = Arc::downgrade(&streams.0);

        drop(streams);
        // Lets the first cleanup tick finish if it upgraded right as `streams` dropped
        tokio::task::yield_now().await;
        time::timeout(Duration::from_secs(1), child_shutdown.cancelled())
            .await
            .expect("dropping Streams cancels its child shutdown token");

        assert!(state.upgrade().is_none());
        assert!(!parent_shutdown.is_cancelled());
    }

    #[tokio::test]
    async fn cancelling_shutdown_stops_streams_right_away() {
        let cache = tempfile::tempdir().unwrap();
        let shutdown = CancellationToken::new();
        let streams = Streams::start_in_cache_folder(unused_pool(), cache.path(), shutdown.clone())
            .await
            .unwrap();

        shutdown.cancel();

        assert!(streams.0.shutdown.token().is_cancelled());
    }
}
