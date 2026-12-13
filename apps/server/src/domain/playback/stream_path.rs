//! Where a stream's files are: the URLs its playlists write, the paths the requests carry, and the
//! folders they're kept in, so that the layout of a Media File's stream lives in one place.
//!
//! ```text
//! video/{video_track}/{quality}.m3u8          a Quality's media playlist
//! video/{video_track}/{quality}/init.mp4      its header, then {n}.m4s for its segments
//! audio/{audio_track}.m3u8                    an Audio Track's media playlist
//! audio/{audio_track}/init.mp4                its header, then {n}.m4s for its segments
//! subtitles/{text_track}.m3u8                 a Text Track Choice's media playlist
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

use uuid::Uuid;

use super::runs::FORMAT_VERSION;
use crate::domain::library::media_files::MediaFileId;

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

    /// Returns whether its segments need a header, the box that says what the stream holds.
    pub(super) const fn has_header(self) -> bool {
        matches!(self, Self::Fmp4)
    }
}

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

/// The name a Quality goes by in the URLs of a stream: the Media File's own video, or the height
/// it's re-encoded at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum QualityName {
    Original,
    /// Named after its height, such as 720p
    Height(i32),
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
        let parts: Vec<&str> = path.split('/').collect();
        match parts.as_slice() {
            ["video", track, playlist] => Some(Self {
                stream: StreamId::Video {
                    track: parse_track(track)?,
                    quality: QualityName::parse(playlist.strip_suffix(".m3u8")?)?,
                },
                file: StreamFileKind::Playlist,
            }),
            ["video", track, quality, file] => Some(Self {
                stream: StreamId::Video {
                    track: parse_track(track)?,
                    quality: QualityName::parse(quality)?,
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
            ["subtitles", playlist] => Some(Self {
                stream: StreamId::Subtitles {
                    track: parse_track(playlist.strip_suffix(".m3u8")?)?,
                },
                file: StreamFileKind::Playlist,
            }),
            // A WebVTT segment stands on its own, so a subtitle stream has no header to ask for
            ["subtitles", track, file] => Some(Self {
                stream: StreamId::Subtitles {
                    track: parse_track(track)?,
                },
                file: StreamFileKind::Segment(file_number(file, SegmentFormat::WebVtt.suffix())?),
            }),
            _ => None,
        }
    }
}

impl StreamId {
    /// Returns the path of its media playlist, under the Media File's stream, which the master
    /// playlist writes.
    pub(super) fn playlist_path(self) -> String {
        match self {
            Self::Video { track, quality } => format!("video/{track}/{quality}.m3u8"),
            Self::Audio { track } => format!("audio/{track}.m3u8"),
            Self::Subtitles { track } => format!("subtitles/{track}.m3u8"),
        }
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
        self.format()
            .has_header()
            .then(|| format!("{}/{HEADER_FILE_NAME}", self.segments_folder_name()))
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

/// Returns the number an fMP4 segment's file name holds, such as 12 for `12.m4s`: the name a
/// request asks for, or the path ffmpeg names on its output. Returns None for any other file, such
/// as a stream's header.
pub(super) fn segment_number(path: &str) -> Option<usize> {
    file_number(path, SEGMENT_SUFFIX)
}

/// Returns the number a file's name holds before this extension, such as 12 for `12.vtt`.
fn file_number(path: &str, suffix: &str) -> Option<usize> {
    let name = path.trim().rsplit('/').next()?;
    name.strip_suffix(suffix)?.parse().ok()
}

impl StreamFileKind {
    /// Reads the name of a stream file: its header, or a segment such as `12.m4s`.
    fn parse(file: &str) -> Option<Self> {
        if file == HEADER_FILE_NAME {
            return Some(Self::Header);
        }
        segment_number(file).map(Self::Segment)
    }
}

impl QualityName {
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

impl Display for QualityName {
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
                quality: QualityName::Original,
            },
            StreamId::Video {
                track: track(),
                quality: QualityName::Height(720),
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
            "video/00000000-0000-0000-0000-000000000001/0p/12.m4s",
            "audio/00000000-0000-0000-0000-000000000001/../secret",
        ] {
            assert_eq!(StreamPath::parse(path), None, "{path} is no stream file");
        }
    }
}
