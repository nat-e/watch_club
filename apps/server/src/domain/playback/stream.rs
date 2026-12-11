//! One stream of a Media File: a Quality of its video, one of its Audio Tracks, or one of its Text
//! Track Choices. It knows where it's cut, where its files are in the cache folder, and the runs
//! making more segments.
//!
//! Every viewer of the Media File shares its streams, whatever their language: a segment is made
//! once, by the first player that asks for it.

use std::path::{Path, PathBuf};

use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use super::{
    StreamError, StreamFile,
    observability::{self, SegmentSource, StreamKind},
    playlists,
    qualities::{VideoOutput, qualities},
    runs::{Fmp4Output, RunOutput, RunTarget, StreamRuns},
    segments::Segments,
    stream_path::{self, StreamFileKind, StreamId},
    tracks,
};
use crate::domain::library::media_files::{MediaFileId, SavedVideo};

/// A stream the server is playing: where it's cut, where its files are in the cache folder, and
/// the runs making its segments.
#[derive(Debug)]
pub(super) struct PlayingStream {
    id: StreamId,
    segments: Segments,
    /// Where its files are in the cache folder
    folder: PathBuf,
    runs: StreamRuns,
}

impl PlayingStream {
    /// Opens the stream of this Media File, or returns None when it has no such track or Quality,
    /// such as after an import read its file again.
    pub(super) fn open(
        video: &SavedVideo,
        media_file_id: MediaFileId,
        id: StreamId,
        streams_folder: &Path,
        shutdown: CancellationToken,
    ) -> Option<Self> {
        // Where the video is cut, which its audio shares and its subtitles are cut over
        let video_segments = Segments::of_keyframes(&video.keyframes, video.duration);

        let (file, stream_index, output, segments) = match id {
            StreamId::Video { track, quality } => {
                if video.video_track.id != track {
                    return None;
                }
                let played = qualities(video)
                    .into_iter()
                    .find(|played| played.name == quality)?;
                let output = match played.video {
                    VideoOutput::Copy => Fmp4Output::CopiedVideo {
                        codec: video.video_track.track.codec.clone(),
                    },
                    VideoOutput::Encode(encoded) => Fmp4Output::EncodedVideo(encoded),
                };
                (
                    video.path.clone(),
                    video.video_track.track.stream_index,
                    RunOutput::Fmp4(output),
                    video_segments,
                )
            }
            StreamId::Audio { track } => {
                let audio = video.audio_tracks.iter().find(|audio| audio.id == track)?;
                (
                    video.path.clone(),
                    audio.track.stream_index,
                    RunOutput::Fmp4(Fmp4Output::Audio),
                    video_segments,
                )
            }
            StreamId::Subtitles { track } => {
                let choices = tracks::text_track_choices(
                    &video.text_tracks,
                    video.original_language.as_deref(),
                );
                let text = choices.into_iter().find(|text| text.id == track)?;
                (
                    text.path.clone(),
                    text.track.stream_index,
                    RunOutput::Subtitles,
                    Segments::of_subtitles(&video_segments),
                )
            }
        };

        let folder = stream_path::stream_folder(streams_folder, media_file_id, id);
        let runs = StreamRuns::new(RunTarget {
            media_file_id,
            file,
            stream_index,
            output,
            segments: segments.clone(),
            runs_folder: stream_path::runs_folder(streams_folder),
            stream_folder: folder.clone(),
            shutdown,
        });

        Some(Self {
            id,
            segments,
            folder,
            runs,
        })
    }

    /// Returns what it makes, which its traces and metrics name.
    pub(super) fn kind(&self) -> StreamKind {
        self.runs.kind()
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
                &self.segments,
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

        let header = self.runs.make_header().await?;
        Ok(StreamFile::header(header))
    }

    /// Returns the segment, from the cache folder or from the run that makes it.
    async fn get_or_make_segment(&self, number: usize) -> Result<StreamFile, StreamError> {
        if number >= self.segments.count() {
            return Err(StreamError::NotFound);
        }
        let asked_at = Instant::now();
        let format = self.id.format();
        let path = stream_path::segment_path(format, &self.folder, number);

        if let Some(segment) = read_file(&path).await? {
            observability::segment_served(self.kind(), SegmentSource::Cache, asked_at.elapsed());
            return Ok(StreamFile::segment(segment, format));
        }

        let segment = self
            .runs
            .make_segment(number)
            .await
            .map_err(StreamError::Internal)?;
        observability::segment_served(self.kind(), SegmentSource::Run, asked_at.elapsed());
        Ok(StreamFile::segment(segment, format))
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
