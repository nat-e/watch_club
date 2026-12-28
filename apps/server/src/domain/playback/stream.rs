//! One stream of a Media File: a Quality of its video, one of its Audio Tracks, or one of its Text
//! Tracks. It knows where it's cut, and the runs that make and read its cached files.
//!
//! Every viewer of the Media File shares its streams, whatever their language: a segment is made
//! once, by the first player that asks for it.

use std::path::Path;

use tokio_util::sync::CancellationToken;

use super::{
    StreamError, StreamFile,
    observability::StreamKind,
    playlists,
    qualities::{VideoOutput, qualities},
    runs::{Fmp4Output, FollowedRuns, RunOutput, RunTarget, StreamRuns},
    segments::Segments,
    stream_path::{self, StreamFileKind, StreamId},
    tracks,
};
use crate::domain::{
    accounts::users::UserId,
    library::media_files::{MediaFileId, SavedVideo},
};

/// A stream the server is playing: where it's cut, and the runs making its files.
#[derive(Debug)]
pub(super) struct PlayingStream {
    id: StreamId,
    segments: Segments,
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
        followed_runs: FollowedRuns,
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
                // Whichever the User's Text Track Choices are, as every viewer shares the stream
                let text = tracks::find_streamable_text_track(video, track)?;
                (
                    text.path.clone(),
                    text.track.stream_index,
                    RunOutput::Subtitles {
                        language: text.track.language.clone(),
                    },
                    Segments::of_subtitles(&video_segments),
                )
            }
        };

        let target = RunTarget {
            media_file_id,
            file,
            stream_index,
            output,
            segments: segments.clone(),
            runs_folder: stream_path::runs_folder(streams_folder),
            stream_folder: stream_path::stream_folder(streams_folder, media_file_id, id),
            shutdown,
        };
        let runs = StreamRuns::new(target, followed_runs);

        Some(Self { id, segments, runs })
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
    /// header its segments need, or a segment, which says where the viewer is in the stream.
    pub(super) async fn get_or_make(
        &self,
        file: StreamFileKind,
        stream_token: &str,
        viewer: UserId,
    ) -> Result<StreamFile, StreamError> {
        match file {
            StreamFileKind::Playlist => Ok(StreamFile::playlist(playlists::media_playlist(
                self.id,
                &self.segments,
                stream_token,
            ))),
            StreamFileKind::Header => self.get_or_make_header().await,
            StreamFileKind::Segment(number) => self.get_or_make_segment(number, viewer).await,
        }
    }

    /// Returns the header the stream's segments need, which a short ffmpeg run writes when no run
    /// has written it yet.
    async fn get_or_make_header(&self) -> Result<StreamFile, StreamError> {
        let header = self
            .runs
            .get_or_make_header()
            .await?
            .ok_or(StreamError::NotFound)?;
        Ok(StreamFile::header(header))
    }

    /// Returns the segment, from the cache folder or from the run that makes it.
    async fn get_or_make_segment(
        &self,
        number: usize,
        viewer: UserId,
    ) -> Result<StreamFile, StreamError> {
        if number >= self.segments.count() {
            return Err(StreamError::NotFound);
        }

        let segment = self.runs.get_or_make_segment(number, viewer).await?;
        Ok(StreamFile::segment(segment, self.id.format()))
    }
}
