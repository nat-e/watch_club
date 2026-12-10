//! One stream of a Media File: a Quality of its video, one of its Audio Tracks, or one of its Text
//! Track Choices. It knows where it's cut, where its files are in the cache folder, and which runs
//! are making more segments.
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
    tracks,
};
use crate::domain::library::media_files::MediaFileId;

/// How long a request waits for the segment a run is making. Players give up first, and come back
const SEGMENT_TIMEOUT: Duration = Duration::from_secs(60);

/// How many runs a segment waits for before the request fails: one more after a run died
const ATTEMPTS: u32 = 2;

/// A stream the server is playing: what its files are made from, which it reads once, where they
/// are in the cache folder, and the runs making its segments.
#[derive(Debug)]
pub(super) struct PlayingStream {
    media_file_id: MediaFileId,
    id: StreamId,
    source: StreamSource,
    /// Where its files are in the cache folder
    folder: PathBuf,
    /// Where its runs write before their segments are finished
    runs_folder: PathBuf,
    runs: StreamRuns,
    /// Stops its runs when the server stops
    shutdown: CancellationToken,
}

/// What a stream is made from: the file on disk, where it's cut, and what ffmpeg makes of it.
#[derive(Debug)]
pub(super) struct StreamSource {
    /// The video, or the Subtitle File a Text Track is in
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
    fn is_running(&self) -> bool {
        self.going().iter().any(|run| run.is_going())
    }

    /// Returns the run making the segment: the one already making it, else the one `start` gives,
    /// which it keeps until that run ends.
    fn making(&self, segment: usize, start: impl FnOnce() -> Arc<Run>) -> Arc<Run> {
        let mut runs = self.going();
        runs.retain(|run| run.is_going());
        if let Some(run) = runs.iter().find(|run| run.makes(segment)) {
            return Arc::clone(run);
        }

        let run = start();
        runs.push(Arc::clone(&run));
        run
    }

    /// Returns the runs. A panicking request leaves them whole, as a run only ever reports its own
    /// progress, so a poisoned lock goes on serving.
    fn going(&self) -> MutexGuard<'_, Vec<Arc<Run>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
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
            // A picture-based Text Track has no stream: no playlist offers it, as only OCR could
            // turn it into WebVTT
            StreamId::Subtitles { track } => {
                let text = video
                    .text_tracks
                    .iter()
                    .find(|text| text.id == track && tracks::is_text(text))?;
                Some(Self {
                    file: text.path.clone(),
                    stream_index: text.stream_index,
                    output: RunOutput::Subtitles,
                    segments: Segments::of_subtitles(&video.keyframe_times, video.duration),
                })
            }
        }
    }
}

impl PlayingStream {
    /// Returns the stream the server starts playing: what it's made from, where its files sit in
    /// the cache folder, and where its runs write until their segments are finished.
    pub(super) fn new(
        media_file_id: MediaFileId,
        id: StreamId,
        source: StreamSource,
        folder: PathBuf,
        runs_folder: PathBuf,
        shutdown: CancellationToken,
    ) -> Self {
        Self {
            media_file_id,
            id,
            source,
            folder,
            runs_folder,
            runs: StreamRuns::default(),
            shutdown,
        }
    }

    /// Returns what it makes, which its traces and metrics name.
    pub(super) fn kind(&self) -> StreamKind {
        self.source.output.kind()
    }

    /// Returns whether a run is still making its segments, which says that its Media File is still
    /// being played.
    pub(super) fn is_running(&self) -> bool {
        self.runs.is_running()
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
                self.id,
                &self.source.segments,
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

        // Every run writes the same header, so this one reads from the stream's first segment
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
        if number >= self.source.segments.count() {
            return Err(StreamError::NotFound);
        }
        let asked_at = Instant::now();
        let path = stream_path::segment_path(self.id, &self.folder, number);

        if let Some(segment) = read_file(&path).await? {
            observability::segment_served(self.kind(), SegmentSource::Cache, asked_at.elapsed());
            return Ok(self.segment_file(segment));
        }

        for _ in 0..ATTEMPTS {
            let run = self.runs.making(number, || Run::start(self.plan(number)));
            match run.wait_for(number, SEGMENT_TIMEOUT).await {
                Wait::Made | Wait::RunEnded => {}
                Wait::TimedOut => break,
            }
            if let Some(segment) = read_file(&path).await? {
                observability::segment_served(self.kind(), SegmentSource::Run, asked_at.elapsed());
                return Ok(self.segment_file(segment));
            }
        }

        Err(StreamError::Internal(anyhow::anyhow!(
            "no ffmpeg run made the segment {number} of a {} stream",
            self.kind().name(),
        )))
    }

    /// Returns one of its segments as the request answers with it: an fMP4 segment of video or
    /// audio, or a WebVTT segment of subtitles.
    fn segment_file(&self, bytes: Vec<u8>) -> StreamFile {
        match self.id {
            StreamId::Video { .. } | StreamId::Audio { .. } => StreamFile::segment(bytes),
            StreamId::Subtitles { .. } => StreamFile::subtitles(bytes),
        }
    }

    /// Returns what a run that makes this segment does: it starts one segment earlier, unless the
    /// stream starts there, and stops after about 2 minutes of video. A subtitle run makes its one
    /// segment.
    fn plan(&self, segment: usize) -> RunPlan {
        RunPlan {
            media_file_id: self.media_file_id,
            stream: self.id,
            file: self.source.file.clone(),
            stream_index: self.source.stream_index,
            output: self.source.output.clone(),
            segments: self.source.segments.clone(),
            segment,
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
