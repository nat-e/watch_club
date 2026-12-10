//! The paths of a stream's files, which the playlists write and the requests carry, so that the
//! layout of a Media File's stream lives in one place:
//!
//! ```text
//! video/{video_track}/{quality}.m3u8          a Quality's media playlist
//! video/{video_track}/{quality}/init.mp4      its header, then {n}.m4s for its segments
//! audio/{audio_track}.m3u8                    an Audio Track's media playlist
//! audio/{audio_track}/init.mp4                its header, then {n}.m4s for its segments
//! ```
//!
//! A stream's folder in the cache has the path of its segments, so that one layout serves the URLs
//! and the disk.

use std::fmt::{self, Display, Formatter};

use uuid::Uuid;

/// The name of a stream's header, the fMP4 box that its segments all need
pub(super) const INIT_FILE_NAME: &str = "init.mp4";

/// The ID of a Video or Audio Track, which an import gives again whenever it reads its file, so
/// that a changed file never reuses the stream files of its old tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct TrackId(Uuid);

impl TrackId {
    pub(super) const fn new(id: Uuid) -> Self {
        Self(id)
    }
}

impl Display for TrackId {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// One stream of a Media File: a Quality of its video, or one of its Audio Tracks. Every viewer of
/// the Media File shares it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum StreamId {
    Video { track: TrackId, quality: Quality },
    Audio { track: TrackId },
}

/// A version of a Media File's video that the Player can play: its own video, copied, or the video
/// re-encoded in H.264 at a height.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Quality {
    Original,
    /// Named after its height, such as 720p
    Height(i32),
}

/// A file of a stream: its media playlist, its header or one of its segments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StreamFileKind {
    Playlist,
    Init,
    /// Its number, from 0
    Segment(usize),
}

/// What a request asks for under a Media File's stream: which stream, and which of its files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StreamPath {
    pub(super) stream: StreamId,
    pub(super) file: StreamFileKind,
}

impl StreamPath {
    /// Reads the path of a stream file, such as `video/{track}/720p/12.m4s`, or returns None when
    /// no stream file has that path.
    pub(super) fn parse(path: &str) -> Option<Self> {
        let parts: Vec<&str> = path.split('/').collect();
        match parts.as_slice() {
            ["video", track, playlist] => Some(Self {
                stream: StreamId::Video {
                    track: parse_track(track)?,
                    quality: Quality::parse(playlist.strip_suffix(".m3u8")?)?,
                },
                file: StreamFileKind::Playlist,
            }),
            ["video", track, quality, file] => Some(Self {
                stream: StreamId::Video {
                    track: parse_track(track)?,
                    quality: Quality::parse(quality)?,
                },
                file: StreamFileKind::parse(file)?,
            }),
            ["audio", playlist] => Some(Self {
                stream: StreamId::Audio {
                    track: parse_track(playlist.strip_suffix(".m3u8")?)?,
                },
                file: StreamFileKind::Playlist,
            }),
            ["audio", track, file] => Some(Self {
                stream: StreamId::Audio {
                    track: parse_track(track)?,
                },
                file: StreamFileKind::parse(file)?,
            }),
            _ => None,
        }
    }
}

impl StreamId {
    /// Returns the path of its media playlist, under the Media File's stream.
    pub(super) fn playlist_path(self) -> String {
        match self {
            Self::Video { track, quality } => format!("video/{track}/{quality}.m3u8"),
            Self::Audio { track } => format!("audio/{track}.m3u8"),
        }
    }

    /// Returns the path of its segments' folder, under the Media File's stream. Its media playlist
    /// sits beside that folder, so the URLs it writes start with the folder's name.
    pub(super) fn segments_path(self) -> String {
        match self {
            Self::Video { track, quality } => format!("video/{track}/{quality}"),
            Self::Audio { track } => format!("audio/{track}"),
        }
    }

    /// Returns the name of its segments' folder, which the URLs of its media playlist start with.
    pub(super) fn segments_folder_name(self) -> String {
        match self {
            Self::Video { quality, .. } => quality.to_string(),
            Self::Audio { track } => track.to_string(),
        }
    }
}

impl StreamFileKind {
    /// Reads the name of a stream file: its header, or a segment such as `12.m4s`.
    fn parse(file: &str) -> Option<Self> {
        if file == INIT_FILE_NAME {
            return Some(Self::Init);
        }
        let number = file.strip_suffix(".m4s")?;
        number.parse().ok().map(Self::Segment)
    }
}

/// Returns the name of a segment in its stream's folder, which is also how ffmpeg names it.
pub(super) fn segment_file_name(number: usize) -> String {
    format!("{number}.m4s")
}

impl Quality {
    /// Reads a Quality's name, such as `original` or `720p`.
    fn parse(name: &str) -> Option<Self> {
        if name == "original" {
            return Some(Self::Original);
        }
        let height = name.strip_suffix('p')?;
        height
            .parse()
            .ok()
            .filter(|&height| height > 0)
            .map(Self::Height)
    }
}

impl Display for Quality {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Original => formatter.write_str("original"),
            Self::Height(height) => write!(formatter, "{height}p"),
        }
    }
}

fn parse_track(id: &str) -> Option<TrackId> {
    id.parse().ok().map(TrackId::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track() -> TrackId {
        TrackId::new(Uuid::from_u128(1))
    }

    #[test]
    fn reads_the_paths_it_writes() {
        let streams = [
            StreamId::Video {
                track: track(),
                quality: Quality::Original,
            },
            StreamId::Video {
                track: track(),
                quality: Quality::Height(720),
            },
            StreamId::Audio { track: track() },
        ];

        for stream in streams {
            let playlist = StreamPath::parse(&stream.playlist_path());
            assert_eq!(
                playlist,
                Some(StreamPath {
                    stream,
                    file: StreamFileKind::Playlist,
                }),
            );

            let segment = format!("{}/{}", stream.segments_path(), segment_file_name(12));
            assert_eq!(
                StreamPath::parse(&segment),
                Some(StreamPath {
                    stream,
                    file: StreamFileKind::Segment(12),
                }),
            );
        }
    }

    #[test]
    fn refuses_paths_of_no_stream_file() {
        for path in [
            "",
            "video",
            "video/12/720p/12.m4s",
            "subtitles/00000000-0000-0000-0000-000000000001.m3u8",
            "audio/00000000-0000-0000-0000-000000000001/12.ts",
            "video/00000000-0000-0000-0000-000000000001/720/12.m4s",
            "video/00000000-0000-0000-0000-000000000001/0p/12.m4s",
            "audio/00000000-0000-0000-0000-000000000001/../secret",
        ] {
            assert_eq!(StreamPath::parse(path), None, "{path} is no stream file");
        }
    }
}
