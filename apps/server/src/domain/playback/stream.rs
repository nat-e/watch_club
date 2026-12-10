//! One stream of a Media File: a Quality of its video, or one of its Audio Tracks. It knows where
//! it's cut, where its segments are in the cache folder, and which runs are making more.
//!
//! Every viewer of the Media File shares its streams, whatever their language: a segment is made
//! once, by the first player that asks for it.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use super::{
    StreamError, StreamFile,
    observability::{self, SegmentSource, StreamKind},
    playlists,
    qualities::{VideoOutput, qualities},
    runs::{Run, RunOutput, RunPlan, Wait},
    segments::Segments,
    store::MediaFileVideo,
    stream_path::{self, StreamFileKind, StreamId},
};
use crate::domain::library::media_files::MediaFileId;

/// How long a request waits for the segment a run is making. Players give up first, and come back
const SEGMENT_TIMEOUT: Duration = Duration::from_secs(60);

/// How many runs a segment waits for before the request fails: one more after a run died
const ATTEMPTS: u32 = 2;

/// A stream the server is serving: what its files are made from, which it reads once, and the runs
/// making its segments.
#[derive(Debug)]
pub(super) struct PlayingStream {
    media_file_id: MediaFileId,
    id: StreamId,
    source: StreamSource,
    pub(super) runs: StreamRuns,
}

/// What a stream is made from: the video on disk, where it's cut, and what ffmpeg makes of it.
#[derive(Debug)]
pub(super) struct StreamSource {
    file: PathBuf,
    /// The track's place among the file's streams
    stream_index: i32,
    output: RunOutput,
    segments: Segments,
}

/// The runs making a stream's segments, which the server keeps while the Media File plays, so that
/// requests for the segments one is making wait for it rather than starting another.
#[derive(Debug, Default)]
pub(super) struct StreamRuns(Mutex<Vec<Arc<Run>>>);

impl StreamRuns {
    /// Returns whether a run is still making segments of the stream.
    pub(super) fn is_running(&self) -> bool {
        self.going().iter().any(|run| run.is_going())
    }

    /// Returns the runs. A panicking request leaves them whole, as a run only ever reports its own
    /// progress, so a poisoned lock goes on serving.
    fn going(&self) -> MutexGuard<'_, Vec<Arc<Run>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl PlayingStream {
    pub(super) fn new(media_file_id: MediaFileId, id: StreamId, source: StreamSource) -> Self {
        Self {
            media_file_id,
            id,
            source,
            runs: StreamRuns::default(),
        }
    }
}

impl StreamSource {
    /// Returns what the stream of this Media File is made from, or None when it has no such track
    /// or Quality, such as after an import read its file again.
    pub(super) fn of(video: &MediaFileVideo, stream: StreamId) -> Option<Self> {
        let segments = Segments::of_keyframes(&video.keyframe_times, video.duration);
        match stream {
            StreamId::Video { track, quality } => {
                if video.video_track.id != track {
                    return None;
                }
                let played = qualities(&video.video_track, video.bit_rate)
                    .into_iter()
                    .find(|played| played.name == quality)?;
                let output = match played.video {
                    VideoOutput::Copy => RunOutput::CopiedVideo {
                        codec: video.video_track.codec.clone(),
                    },
                    VideoOutput::Encode(encoded) => RunOutput::EncodedVideo(encoded),
                };
                Some(Self {
                    file: video.path.clone(),
                    stream_index: video.video_track.stream_index,
                    output,
                    segments,
                })
            }
            StreamId::Audio { track } => {
                let audio = video.audio_tracks.iter().find(|audio| audio.id == track)?;
                Some(Self {
                    file: video.path.clone(),
                    stream_index: audio.stream_index,
                    output: RunOutput::Audio,
                    segments,
                })
            }
        }
    }
}

/// A stream of a Media File, as one request sees it.
pub(super) struct Stream {
    playing: Arc<PlayingStream>,
    /// Where its files are in the cache folder
    folder: PathBuf,
    /// Where its runs write before their segments are finished
    runs_folder: PathBuf,
    shutdown: CancellationToken,
}

impl Stream {
    /// Returns the stream the server is playing, which reads its files in its folder of the cache
    /// and starts the runs that make the missing ones.
    pub(super) const fn new(
        playing: Arc<PlayingStream>,
        folder: PathBuf,
        runs_folder: PathBuf,
        shutdown: CancellationToken,
    ) -> Self {
        Self {
            playing,
            folder,
            runs_folder,
            shutdown,
        }
    }

    /// Returns what it makes, which its traces and metrics name.
    pub(super) fn kind(&self) -> StreamKind {
        self.playing.source.output.kind()
    }

    /// Returns one of the stream's files, made first when no run has yet: its media playlist, the
    /// header its segments need, or a segment.
    pub(super) async fn get_or_make(
        &self,
        file: StreamFileKind,
        stream_token: &str,
    ) -> Result<StreamFile, StreamError> {
        match file {
            StreamFileKind::Playlist => Ok(StreamFile::playlist(playlists::media_playlist(
                self.playing.id,
                &self.playing.source.segments,
                stream_token,
            ))),
            StreamFileKind::Header => self.get_or_make_header().await,
            StreamFileKind::Segment(number) => self.get_or_make_segment(number).await,
        }
    }

    /// Returns the header the stream's segments need, which a short ffmpeg run writes when no run
    /// has written it yet.
    async fn get_or_make_header(&self) -> Result<StreamFile, StreamError> {
        let path = stream_path::header_path(&self.folder);
        if let Some(header) = read_file(&path).await? {
            return Ok(StreamFile::header(header));
        }

        Run::make_header(self.plan(0))
            .await
            .map_err(StreamError::Internal)?;
        let header = read_file(&path)
            .await?
            .ok_or_else(|| StreamError::Internal(anyhow::anyhow!("ffmpeg wrote no header")))?;
        Ok(StreamFile::header(header))
    }

    /// Returns the segment, from the cache folder or from the run that makes it: the one already
    /// making it, else a new one that starts one segment earlier.
    async fn get_or_make_segment(&self, number: usize) -> Result<StreamFile, StreamError> {
        if number >= self.playing.source.segments.count() {
            return Err(StreamError::NotFound);
        }
        let asked_at = Instant::now();
        let path = stream_path::segment_path(&self.folder, number);

        if let Some(segment) = read_file(&path).await? {
            observability::segment_served(self.kind(), SegmentSource::Cache, asked_at.elapsed());
            return Ok(StreamFile::segment(segment));
        }

        for _ in 0..ATTEMPTS {
            let run = self.run_making(number);
            match run.wait_for(number, SEGMENT_TIMEOUT).await {
                Wait::Made | Wait::RunEnded => {}
                Wait::TimedOut => break,
            }
            if let Some(segment) = read_file(&path).await? {
                observability::segment_served(self.kind(), SegmentSource::Run, asked_at.elapsed());
                return Ok(StreamFile::segment(segment));
            }
        }

        Err(StreamError::Internal(anyhow::anyhow!(
            "no ffmpeg run made the segment {number} of a {} stream",
            self.kind().name(),
        )))
    }

    /// Returns the run that makes the segment: the one already making it, or a new one, which
    /// starts one segment earlier and goes on for about 2 minutes.
    fn run_making(&self, number: usize) -> Arc<Run> {
        let mut runs = self.playing.runs.going();
        runs.retain(|run| run.is_going());
        if let Some(run) = runs.iter().find(|run| run.makes(number)) {
            return Arc::clone(run);
        }

        let run = Run::start(self.plan(number));
        runs.push(Arc::clone(&run));
        run
    }

    /// Returns what a run that makes this segment does: it starts one segment earlier, unless the
    /// stream starts there, and stops after about 2 minutes of video.
    fn plan(&self, number: usize) -> RunPlan {
        let source = &self.playing.source;
        RunPlan {
            media_file_id: self.playing.media_file_id,
            file: source.file.clone(),
            stream_index: source.stream_index,
            output: source.output.clone(),
            segments: source.segments.clone(),
            // It reads from the segment before, and throws that one away
            first_segment: number.saturating_sub(1),
            last_segment: source.segments.last_in_run(number),
            runs_folder: self.runs_folder.clone(),
            stream_folder: self.folder.clone(),
            shutdown: self.shutdown.clone(),
        }
    }
}

/// Reads a file of the cache folder, or returns None when it isn't there, such as a segment no run
/// has made or that the cleanup deleted.
async fn read_file(path: &Path) -> Result<Option<Vec<u8>>, StreamError> {
    match tokio::fs::read(path).await {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(StreamError::Internal(
            anyhow::Error::new(error).context(format!("failed to read {}", path.display())),
        )),
    }
}
