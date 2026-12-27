//! Where a stream's files are: the URLs its playlists write, the paths the requests carry, and the
//! folders they're kept in, so that the layout of a Media File's stream lives in one place.
//!
//! ```text
//! video/{video_track}/{quality}.m3u8          a Quality's media playlist
//! video/{video_track}/{quality}/init.mp4      its header, then {n}.m4s for its segments
//! audio/{audio_track}.m3u8                    an Audio Track's media playlist
//! audio/{audio_track}/init.mp4                its header, then {n}.m4s for its segments
//! subtitles/{text_track}.m3u8                 a Text Track's media playlist
//! subtitles/{text_track}/{n}.vtt              its segments, which need no header
//! ```
//!
//! The cache folder keeps each stream's files under the path of its segments, below the version of
//! the format they were made in: `v{format}/{media_file}/audio/{audio_track}/12.m4s`. A media
//! playlist sits beside that folder, so the URLs it writes start with the folder's name.

use std::{
    fmt::{self, Display, Formatter},
    path::{Path, PathBuf},
};

use super::runs::FORMAT_VERSION;
use crate::domain::library::{
    media_files::MediaFileId,
    tracks::{Definition, TrackId},
};

/// The name of a stream's header, the fMP4 box that its segments all need
const HEADER_FILE_NAME: &str = "init.mp4";

/// The folder the runs write in, which the server empties at every start
const RUNS_FOLDER: &str = "runs";

/// What the name of a video or audio segment ends with, the extension of an fMP4 segment
const SEGMENT_SUFFIX: &str = ".m4s";

/// What the name of a subtitle segment ends with, the extension of a WebVTT file
const SUBTITLE_SEGMENT_SUFFIX: &str = ".vtt";

/// What a stream's segments are: the fMP4 of video and audio, or the WebVTT of subtitles. It says
/// what names they go by, what a request serves them as, and whether they need a header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SegmentFormat {
    /// fMP4 segments, which all need their stream's header
    Fmp4,
    /// WebVTT segments, which stand on their own
    WebVtt,
}

impl SegmentFormat {
    /// Returns what the names of its segments end with, such as `.m4s`.
    const fn suffix(self) -> &'static str {
        match self {
            Self::Fmp4 => SEGMENT_SUFFIX,
            Self::WebVtt => SUBTITLE_SEGMENT_SUFFIX,
        }
    }

    /// Returns the MIME type a request answers one of its segments with.
    pub(super) const fn content_type(self) -> &'static str {
        match self {
            Self::Fmp4 => "video/iso.segment",
            Self::WebVtt => "text/vtt",
        }
    }
}

/// One stream of a Media File: a Quality of its video, one of its Audio Tracks, or one of its Text
/// Track Choices. Every viewer of the Media File shares it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum StreamId {
    Video {
        track: TrackId,
        quality: QualityName,
    },
    Audio {
        track: TrackId,
    },
    Subtitles {
        track: TrackId,
    },
}

/// The name a Quality goes by, in the URLs of a stream and in the apps: the Media File's own video, or
/// the Definition it's re-encoded in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum QualityName {
    Original,
    /// Named after the usual height of its Definition, such as `720p`, whatever its own height
    Encoded(Definition),
}

/// A file of a stream: its media playlist, the header its segments need, or one of its segments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StreamFileKind {
    Playlist,
    Header,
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
        if let Some(playlist) = path.strip_suffix(".m3u8") {
            let parts: Vec<&str> = playlist.split('/').collect();
            return Some(Self {
                stream: StreamId::parse(&parts)?,
                file: StreamFileKind::Playlist,
            });
        }

        let parts: Vec<&str> = path.split('/').collect();
        let (file, stream_parts) = parts.split_last()?;
        let stream = StreamId::parse(stream_parts)?;
        Some(Self {
            stream,
            file: StreamFileKind::parse(stream.format(), file)?,
        })
    }
}

impl StreamId {
    /// Reads the parts of a stream's path, such as `["video", track, "720p"]`, or returns None
    /// when they name no stream.
    fn parse(parts: &[&str]) -> Option<Self> {
        match parts {
            ["video", track, quality] => Some(Self::Video {
                track: track.parse().ok()?,
                quality: QualityName::parse(quality)?,
            }),
            ["audio", track] => Some(Self::Audio {
                track: track.parse().ok()?,
            }),
            ["subtitles", track] => Some(Self::Subtitles {
                track: track.parse().ok()?,
            }),
            _ => None,
        }
    }

    /// Returns the path of its media playlist, under the Media File's stream, which the master
    /// playlist writes.
    pub(super) fn playlist_path(self) -> String {
        format!("{}.m3u8", self.segments_path())
    }

    /// Returns what its segments are made of, which says how they're named and served.
    pub(super) const fn format(self) -> SegmentFormat {
        match self {
            Self::Video { .. } | Self::Audio { .. } => SegmentFormat::Fmp4,
            Self::Subtitles { .. } => SegmentFormat::WebVtt,
        }
    }

    /// Returns the URL of its header, relative to its media playlist, or None when its segments
    /// need none.
    pub(super) fn header_url(self) -> Option<String> {
        match self.format() {
            SegmentFormat::Fmp4 => Some(format!(
                "{}/{HEADER_FILE_NAME}",
                self.segments_folder_name()
            )),
            SegmentFormat::WebVtt => None,
        }
    }

    /// Returns the URL of one of its segments, relative to its media playlist.
    pub(super) fn segment_url(self, number: usize) -> String {
        format!(
            "{}/{number}{}",
            self.segments_folder_name(),
            self.format().suffix(),
        )
    }

    /// Returns the path of its segments, under the Media File's stream.
    fn segments_path(self) -> String {
        match self {
            Self::Video { track, quality } => format!("video/{track}/{quality}"),
            Self::Audio { track } => format!("audio/{track}"),
            Self::Subtitles { track } => format!("subtitles/{track}"),
        }
    }

    /// Returns the name of the folder its segments are in, which its media playlist sits beside.
    fn segments_folder_name(self) -> String {
        match self {
            Self::Video { quality, .. } => quality.to_string(),
            Self::Audio { track } | Self::Subtitles { track } => track.to_string(),
        }
    }
}

/// Returns the folder of the Media File's stream in the cache, under the version of the format its
/// segments are made in: a WatchClub that makes them differently serves none of them.
pub(super) fn stream_folder(
    streams_folder: &Path,
    media_file_id: MediaFileId,
    stream: StreamId,
) -> PathBuf {
    streams_folder
        .join(format_folder_name())
        .join(media_file_id.to_string())
        .join(stream.segments_path())
}

/// Returns the name of the folder that holds every stream made in this format.
pub(super) fn format_folder_name() -> String {
    format!("v{FORMAT_VERSION}")
}

/// Returns the folder the runs write in, beside the streams they make segments for.
pub(super) fn runs_folder(streams_folder: &Path) -> PathBuf {
    streams_folder.join(RUNS_FOLDER)
}

/// Returns the path of the header in a stream's folder, which ffmpeg writes with its first segment.
pub(super) fn header_path(folder: &Path) -> PathBuf {
    folder.join(HEADER_FILE_NAME)
}

/// Returns the path of a segment of this format in a stream's folder.
pub(super) fn segment_path(format: SegmentFormat, folder: &Path, number: usize) -> PathBuf {
    folder.join(format!("{number}{}", format.suffix()))
}

/// Returns the pattern that names the segments ffmpeg writes in the folder, which the server then
/// moves into the stream's folder under the same names.
pub(super) fn segment_pattern(folder: &Path) -> PathBuf {
    folder.join(format!("%d{SEGMENT_SUFFIX}"))
}

/// Returns the number of an fMP4 segment that ffmpeg named on its output, such as 12 for
/// `/cache/runs/1/12.m4s`, or None for any other line, such as a stream's header.
pub(super) fn segment_number(line: &str) -> Option<usize> {
    let name = line.trim().rsplit('/').next()?;
    name.strip_suffix(SEGMENT_SUFFIX)?.parse().ok()
}

impl StreamFileKind {
    /// Reads the name of a file inside a stream's folder: its header when the format uses one, or
    /// a segment such as `12.m4s` or `0.vtt`.
    fn parse(format: SegmentFormat, file: &str) -> Option<Self> {
        if format == SegmentFormat::Fmp4 && file == HEADER_FILE_NAME {
            return Some(Self::Header);
        }
        let number = file.strip_suffix(format.suffix())?.parse().ok()?;
        Some(Self::Segment(number))
    }
}

impl QualityName {
    /// Reads a Quality's name, such as `original` or `720p`.
    pub(super) fn parse(name: &str) -> Option<Self> {
        match name {
            "original" => Some(Self::Original),
            "1080p" => Some(Self::Encoded(Definition::Hd1080)),
            "720p" => Some(Self::Encoded(Definition::Hd720)),
            "480p" => Some(Self::Encoded(Definition::Sd)),
            _ => None,
        }
    }
}

impl Display for QualityName {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Original => formatter.write_str("original"),
            Self::Encoded(definition) => {
                let (_, usual_height) = definition.usual_size();
                write!(formatter, "{usual_height}p")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    fn track() -> TrackId {
        TrackId::new(Uuid::from_u128(1))
    }

    #[test]
    fn reads_the_paths_it_writes() {
        let streams = [
            StreamId::Video {
                track: track(),
                quality: QualityName::Original,
            },
            StreamId::Video {
                track: track(),
                quality: QualityName::Encoded(Definition::Hd720),
            },
            StreamId::Video {
                track: track(),
                quality: QualityName::Encoded(Definition::Sd),
            },
            StreamId::Audio { track: track() },
            StreamId::Subtitles { track: track() },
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

            // Its header and segments sit under the folder beside its playlist
            let folder = stream
                .playlist_path()
                .rsplit_once('/')
                .unwrap()
                .0
                .to_owned();
            let header = stream
                .header_url()
                .map(|url| (url, StreamFileKind::Header))
                .into_iter();
            for (url, file) in header.chain([(stream.segment_url(12), StreamFileKind::Segment(12))])
            {
                assert_eq!(
                    StreamPath::parse(&format!("{folder}/{url}")),
                    Some(StreamPath { stream, file }),
                    "{folder}/{url}",
                );
            }
        }
    }

    #[test]
    fn keeps_a_streams_files_where_its_urls_say() {
        let stream = StreamId::Audio { track: track() };
        let media_file_id = MediaFileId::from_bytes(*Uuid::from_u128(2).as_bytes());

        let folder = stream_folder(Path::new("/cache/streams"), media_file_id, stream);

        assert!(
            folder.ends_with(format!("audio/{}", track())),
            "{}",
            folder.display(),
        );
        assert!(
            segment_path(stream.format(), &folder, 12).ends_with("12.m4s"),
            "the segment keeps the name of its URL",
        );

        let subtitles = StreamId::Subtitles { track: track() };
        let folder = stream_folder(Path::new("/cache/streams"), media_file_id, subtitles);
        assert!(
            segment_path(subtitles.format(), &folder, 12).ends_with("12.vtt"),
            "a subtitle segment is a WebVTT file",
        );
    }

    #[test]
    fn reads_the_number_of_a_segment_file() {
        // The name a request asks for, and the path ffmpeg names on its output
        assert_eq!(segment_number("12.m4s"), Some(12));
        assert_eq!(segment_number("/cache/runs/a/12.m4s"), Some(12));
        assert_eq!(segment_number("init.mp4"), None);
    }

    #[test]
    fn refuses_paths_of_no_stream_file() {
        for path in [
            "",
            "video",
            "video/12/720p/12.m4s",
            "subtitles/00000000-0000-0000-0000-000000000001/init.mp4",
            "subtitles/00000000-0000-0000-0000-000000000001/12.m4s",
            "audio/00000000-0000-0000-0000-000000000001/12.ts",
            "video/00000000-0000-0000-0000-000000000001/720/12.m4s",
            "video/00000000-0000-0000-0000-000000000001/812p/12.m4s",
            "audio/00000000-0000-0000-0000-000000000001/ 12.m4s ",
            "audio/00000000-0000-0000-0000-000000000001/../secret",
        ] {
            assert_eq!(StreamPath::parse(path), None, "{path} is no stream file");
        }
    }
}
