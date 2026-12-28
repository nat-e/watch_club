//! The Video, Audio and Text Tracks of Media Files, as ffprobe reads them from a video or a Subtitle
//! File, corrected with what their titles and names say.
//!
//! Files often tag their tracks wrongly, or not at all: a French release can carry both VFF and VFQ
//! audio, told apart only by their titles, and full subtitles flagged forced. Reading a file
//! corrects them once, and the Library saves the corrected tracks, which the Media Browser shows
//! and the Player will read.

mod ffprobe;
mod keyframes;
mod languages;
mod titles;

use std::{
    fmt::{self, Display, Formatter},
    iter,
    path::{Path, PathBuf},
    str::FromStr,
    time::Duration,
};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

#[cfg(test)]
pub(in crate::domain::library) use self::keyframes::test_videos;
pub(in crate::domain::library) use self::languages::canonical_tag;
use self::{
    ffprobe::Probe,
    keyframes::{Container, Timeline, as_f64, packets},
};
pub(crate) use self::{
    languages::{
        filter_by_language, language_of, region_of, same_language, spoken_language_of, tag_in_title,
    },
    titles::{Title, region_words},
};
use crate::utils::filesystem::extension;

/// The unique ID of a Video, Audio or Text Track, which an import gives again whenever it reads
/// its file, so that a changed file never reuses the stream files of its old tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(transparent)]
pub struct TrackId(Uuid);

impl TrackId {
    /// Returns the ID for this UUID.
    pub const fn new(id: Uuid) -> Self {
        Self(id)
    }
}

impl Display for TrackId {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl FromStr for TrackId {
    type Err = uuid::Error;

    fn from_str(id: &str) -> Result<Self, Self::Err> {
        id.parse().map(Self)
    }
}

/// The fewest lines per minute of its video a full Text Track has, as a forced one only translates
/// a few lines. Some full ones have fewer, such as 2.3 in a film of few words, so this count only
/// checks a track that a flag or a name says is forced
const FULL_TRACK_MIN_LINES_PER_MINUTE: f64 = 5.0;

/// What a video holds: its format, duration and bit rate, its tracks, corrected, and its
/// Keyframes.
#[derive(Clone, Debug, PartialEq)]
pub struct VideoContents {
    /// ffprobe's name of its container, such as `matroska,webm`
    pub format: String,
    pub duration: Duration,
    /// In bits per second
    pub bit_rate: i64,
    pub video_tracks: Vec<VideoTrack>,
    pub audio_tracks: Vec<AudioTrack>,
    /// Those in the video, without its Subtitle Files'
    pub text_tracks: Vec<TextTrack>,
    /// Those of its Default Video Track, in order
    pub keyframes: Vec<Keyframe>,
}

/// A Keyframe of a video: when it shows, and how many bytes of video it starts, up to the next
/// one.
///
/// The indexes of an MP4 and an AVI say how many bytes their video's own frames take, and so do the
/// frames of a video read whole. A Matroska file's index says only how many bytes every track takes
/// together, which the bit rates it states take the other tracks out of, so its Keyframes' bytes are
/// an estimate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keyframe {
    pub time: Duration,
    pub bytes: u64,
}

/// A picture stream of a video, which cover art isn't.
#[derive(Clone, Debug, PartialEq, Serialize, ToSchema)]
pub struct VideoTrack {
    /// Its place among the video's streams
    pub stream_index: i32,
    /// Such as `hevc`
    pub codec: String,
    /// Such as `Main 10`
    #[schema(required = true)]
    pub profile: Option<String>,
    #[schema(required = true)]
    pub level: Option<i32>,
    pub width: i32,
    pub height: i32,
    #[schema(required = true)]
    pub frame_rate: Option<f64>,
    /// In bits per second
    #[schema(required = true)]
    pub bit_rate: Option<i64>,
    #[schema(required = true)]
    pub bit_depth: Option<i32>,
    /// None for SDR
    #[schema(required = true)]
    pub hdr_format: Option<HdrFormat>,
    pub is_default: bool,
}

/// A sound stream of a video, such as the dialogue in one language, a commentary or an audio
/// description.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct AudioTrack {
    /// Its place among the video's streams
    pub stream_index: i32,
    /// Such as `eac3`
    pub codec: String,
    /// Its language as a canonical BCP 47 tag, with its region or script, such as `fr-CA`
    #[schema(required = true)]
    pub language: Option<String>,
    /// As the file names it
    #[schema(required = true)]
    pub title: Option<String>,
    #[schema(required = true)]
    pub channels: Option<i32>,
    pub is_default: bool,
    pub is_commentary: bool,
    pub is_audio_description: bool,
}

impl AudioTrack {
    /// Returns whether it's the video's own sound, in the original language or dubbed, rather than a
    /// commentary or an audio description.
    pub(crate) const fn is_dialogue(&self) -> bool {
        !self.is_commentary && !self.is_audio_description
    }
}

/// A stream of subtitles, as text or pictures, in a video or in one of its Subtitle Files.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct TextTrack {
    /// Its place among the streams of its file: the video, or its Subtitle File
    pub stream_index: i32,
    /// Such as `subrip`, or `hdmv_pgs_subtitle` for pictures
    pub codec: String,
    /// Its language as a canonical BCP 47 tag, with its region or script, such as `pt-BR`
    #[schema(required = true)]
    pub language: Option<String>,
    /// As the video names it, or what its Subtitle File's name adds to its video's, in lowercase,
    /// such as `fr.forced`
    #[schema(required = true)]
    pub title: Option<String>,
    pub is_default: bool,
    /// Whether it only translates what the audio's language doesn't cover: a Forced Text Track
    pub is_forced: bool,
    /// Whether it also describes sounds, for deaf and hard of hearing viewers: an SDH Text Track
    pub is_sdh: bool,
}

/// The HDR format of a Video Track, with what a Dolby Vision one shows on a screen without Dolby
/// Vision: HDR10, HLG, SDR, or nothing right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, sqlx::Type, ToSchema)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "hdr_format", rename_all = "snake_case")]
pub enum HdrFormat {
    Hdr10,
    Hlg,
    /// Without a fallback, such as profile 5: only a Dolby Vision screen shows it right
    DolbyVision,
    /// Such as profiles 7 and 8.1
    DolbyVisionHdr10,
    /// Such as profile 8.4
    DolbyVisionHlg,
    /// Such as profiles 8.2 and 9
    DolbyVisionSdr,
}

/// How sharp a video is, from the size of its pictures, from the lowest to the highest.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, ToSchema,
)]
pub enum Definition {
    #[serde(rename = "sd")]
    Sd,
    #[serde(rename = "720p")]
    Hd720,
    #[serde(rename = "1080p")]
    Hd1080,
    #[serde(rename = "4k")]
    Uhd4k,
}

impl Definition {
    /// Returns every Definition, from the lowest to the highest.
    pub fn all() -> impl Iterator<Item = Self> {
        // A match, so that the compiler asks for the place of a new Definition
        iter::successors(Some(Self::Sd), |definition| match definition {
            Self::Sd => Some(Self::Hd720),
            Self::Hd720 => Some(Self::Hd1080),
            Self::Hd1080 => Some(Self::Uhd4k),
            Self::Uhd4k => None,
        })
    }

    /// Returns the Definition of pictures of this size, in pixels: a film's are often less high than
    /// their Definition's name says, as they leave out its black bars. Pictures taller than wide have
    /// the Definition they'd have on their side.
    pub const fn of_size(width: i32, height: i32) -> Self {
        let (long_side, short_side) = if width >= height {
            (width, height)
        } else {
            (height, width)
        };

        if long_side <= 1024 && short_side <= 576 {
            Self::Sd
        } else if long_side <= 1280 && short_side <= 962 {
            Self::Hd720
        } else if long_side <= 2560 && short_side <= 1440 {
            Self::Hd1080
        } else {
            Self::Uhd4k
        }
    }

    /// Returns the usual width and height, in pixels, of a 16:9 video of this Definition.
    pub const fn usual_size(self) -> (i32, i32) {
        match self {
            Self::Sd => (854, 480),
            Self::Hd720 => (1280, 720),
            Self::Hd1080 => (1920, 1080),
            Self::Uhd4k => (3840, 2160),
        }
    }
}

/// What reading a video without going through its frames gives.
pub(in crate::domain::library) enum VideoReading {
    Read(VideoContents),
    /// Its index or its duration is missing: only its frames say what they hold
    NeedsWholeRead(UnindexedVideo),
}

/// A video a Player could play, whose file doesn't say when its Keyframes show or how long it lasts.
///
/// Its frames say it, at the cost of reading the whole file, so whoever holds it decides when it's
/// worth it.
#[derive(Debug)]
pub(in crate::domain::library) struct UnindexedVideo {
    full_path: PathBuf,
    video: PlayableVideo,
    reason: anyhow::Error,
}

impl UnindexedVideo {
    /// Returns the file's path on the server.
    pub fn full_path(&self) -> &Path {
        &self.full_path
    }

    /// Returns why its index wasn't enough.
    pub const fn reason(&self) -> &anyhow::Error {
        &self.reason
    }

    /// Reads every frame of its Default Video Track, within 30 minutes, and returns what the video
    /// holds. Dropping the future stops ffprobe.
    pub async fn read_whole(&self) -> anyhow::Result<VideoContents> {
        let timeline = packets::read(&self.full_path, &self.video).await?;
        Ok(self.video.contents(timeline))
    }
}

/// Reads the video with ffprobe, then its Keyframes from its index, and returns what it holds, with
/// its tracks corrected.
///
/// It fails when ffprobe can't read the file, and when no Player could play it, such as a file
/// without a video stream. A video whose index or duration can't be read still can be, whole.
pub(in crate::domain::library) async fn read_video(
    full_path: &Path,
) -> anyhow::Result<VideoReading> {
    let probe = ffprobe::probe(full_path).await?;
    let video = PlayableVideo::of(probe)?;

    let reading = match read_timeline(full_path, &video).await {
        Ok(timeline) => VideoReading::Read(video.contents(timeline)),
        Err(reason) => VideoReading::NeedsWholeRead(UnindexedVideo {
            full_path: full_path.to_owned(),
            video,
            reason,
        }),
    };
    Ok(reading)
}

/// Returns what the file says of its Keyframes, in its index, and of how long it lasts.
async fn read_timeline(full_path: &Path, video: &PlayableVideo) -> anyhow::Result<Timeline> {
    let duration = video
        .probe
        .format
        .duration()
        .context("ffprobe found no duration in the file")?;
    let keyframes = keyframes::read_index(full_path, video).await?;
    Ok(Timeline {
        duration,
        keyframes,
    })
}

/// Returns whether the file is a video an import brings in, from its name: the three formats whose
/// Keyframes, which a Player cuts at, `keyframes` reads.
///
/// `media_files::imports_file` answers it for every Media Type, which is what the Sources ask.
pub(crate) fn imports_video(file_name: &str) -> bool {
    extension(file_name)
        .and_then(|extension| Container::of_extension(&extension))
        .is_some()
}

/// Reads the Subtitle File with ffprobe, within 2 minutes, and returns its Text Tracks, corrected
/// with what its label says and its lines per minute of its video.
///
/// Its label is what its name adds to its video's, such as `fr.forced`: the rest, such as `Signs
/// of Thaw (2005)`, names its Movie. A label that says Full makes it full, and one that says Forced,
/// like a flag, makes it forced only with fewer than 5 lines per minute: names are often wrong too.
/// It fails when ffprobe can't read the file, or finds no subtitle stream in it.
pub(in crate::domain::library) async fn read_subtitle_file(
    path: &Path,
    label: &str,
    video_duration: Duration,
) -> anyhow::Result<Vec<TextTrack>> {
    let probe = ffprobe::probe_subtitle_file(path).await?;
    subtitle_file_tracks(&probe, label, video_duration)
}

/// A video a Player could play, from what ffprobe says of it: a file of a format WatchClub imports,
/// which has a size and holds at least one Video Track, corrected.
///
/// It keeps what ffprobe said, which its Keyframes are read with, and `contents` then says what the
/// video holds, with them.
#[derive(Debug)]
struct PlayableVideo {
    probe: Probe,
    container: Container,
    file_bytes: u64,
    video_tracks: Vec<VideoTrack>,
}

impl PlayableVideo {
    /// Returns what ffprobe says of the video, or fails when no Player could play the file, whatever
    /// its frames say.
    fn of(probe: Probe) -> anyhow::Result<Self> {
        let format = &probe.format.name;
        let Some(container) = Container::of(format) else {
            anyhow::bail!("WatchClub doesn't import {format} files");
        };
        let file_bytes = probe
            .format
            .size()
            .context("ffprobe found no size of the file")?;

        let video_tracks = video_tracks(&probe);
        anyhow::ensure!(!video_tracks.is_empty(), "the file has no video stream");

        Ok(Self {
            probe,
            container,
            file_bytes,
            video_tracks,
        })
    }

    /// Returns when the file's times start, which its Keyframes and its duration count from.
    fn starts_at(&self) -> Duration {
        self.probe.format.start_time().unwrap_or_default()
    }

    /// Returns its Default Video Track, the one the Player plays and the Keyframes come from.
    fn default_video_track(&self) -> &VideoTrack {
        default_video_track(&self.video_tracks)
            .expect("a playable video holds at least one Video Track")
    }

    /// Returns what the video holds: its format and tracks, with its duration and Keyframes.
    fn contents(&self, timeline: Timeline) -> VideoContents {
        let audio_tracks: Vec<AudioTrack> = self
            .probe
            .streams
            .iter()
            .filter(|stream| stream.is_audio())
            .filter_map(audio_track)
            .collect();
        let text_tracks = self
            .probe
            .streams
            .iter()
            .filter(|stream| stream.is_subtitle())
            .filter_map(|stream| video_text_track(stream, timeline.duration, &audio_tracks))
            .collect();

        VideoContents {
            format: self.probe.format.name.clone(),
            duration: timeline.duration,
            bit_rate: bit_rate(self.file_bytes, timeline.duration),
            video_tracks: self.video_tracks.clone(),
            audio_tracks,
            text_tracks,
            keyframes: timeline.keyframes,
        }
    }
}

/// Returns the bit rate of a file of this many bytes that lasts this long, in bits per second, and at
/// least 1.
fn bit_rate(file_bytes: u64, duration: Duration) -> i64 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a cast to an integer stops at its largest, and drops less than a bit per second"
    )]
    let bit_rate = (as_f64(file_bytes) * 8.0 / duration.as_secs_f64()) as i64;
    bit_rate.max(1)
}

/// Returns the Video Tracks of the video's picture streams, in the order the file holds them.
fn video_tracks(probe: &Probe) -> Vec<VideoTrack> {
    probe
        .streams
        .iter()
        .filter(|stream| stream.is_video())
        .filter_map(video_track)
        .collect()
}

impl AsRef<VideoTrack> for VideoTrack {
    fn as_ref(&self) -> &VideoTrack {
        self
    }
}

/// Returns the Default Video Track, the one a Media File plays: the Video Track its file marks
/// default, else its first. None without a Video Track.
pub(in crate::domain::library) fn default_video_track<T: AsRef<VideoTrack>>(
    video_tracks: &[T],
) -> Option<&T> {
    video_tracks
        .iter()
        .find(|track| track.as_ref().is_default)
        .or_else(|| video_tracks.first())
}

/// Returns the Text Tracks of what ffprobe says the Subtitle File holds, corrected with its label.
fn subtitle_file_tracks(
    probe: &Probe,
    label: &str,
    video_duration: Duration,
) -> anyhow::Result<Vec<TextTrack>> {
    let title = Title::parse(Some(label));
    let text_tracks: Vec<TextTrack> = probe
        .streams
        .iter()
        .filter(|stream| stream.is_subtitle())
        .filter_map(|stream| {
            let language = title.language(stream.language());
            let is_sdh = stream.is_sdh() || title.says_sdh(language.as_deref());
            let says_forced = title.says_forced().unwrap_or_else(|| stream.is_forced());
            Some(TextTrack {
                stream_index: stream.index,
                codec: stream.codec()?.to_owned(),
                language,
                title: (!label.is_empty()).then(|| label.to_owned()),
                is_default: stream.is_default(),
                is_forced: says_forced
                    && has_few_lines(stream.line_count(), video_duration).unwrap_or(true),
                is_sdh,
            })
        })
        .collect();

    if text_tracks.is_empty() {
        anyhow::bail!("the file has no subtitle stream");
    }
    Ok(text_tracks)
}

/// Returns the Video Track of the stream, or None for one without a codec or a size, which no
/// Player could show.
fn video_track(stream: &ffprobe::Stream) -> Option<VideoTrack> {
    let (width, height) = stream.size()?;
    Some(VideoTrack {
        stream_index: stream.index,
        codec: stream.codec()?.to_owned(),
        profile: stream.profile.clone(),
        level: stream.level(),
        width,
        height,
        frame_rate: stream.frame_rate(),
        bit_rate: stream.bit_rate(),
        bit_depth: stream.bit_depth(),
        hdr_format: stream.hdr_format(),
        is_default: stream.is_default(),
    })
}

/// Returns the Audio Track of the stream, corrected with what its title says, or None for one
/// without a codec.
fn audio_track(stream: &ffprobe::Stream) -> Option<AudioTrack> {
    let title = Title::parse(stream.title());
    Some(AudioTrack {
        stream_index: stream.index,
        codec: stream.codec()?.to_owned(),
        language: title.language(stream.language()),
        title: stream.title().map(str::to_owned),
        channels: stream.channels(),
        is_default: stream.is_default(),
        is_commentary: stream.is_commentary() || title.says_commentary(),
        is_audio_description: stream.is_audio_description() || title.says_audio_description(),
    })
}

/// Returns the Text Track of a subtitle stream of the video, corrected with what its title says, or
/// None for one without a codec.
///
/// A title that says Forced or Full wins. Otherwise, a track its file flags forced is forced when
/// it has fewer than 5 lines per minute of the video, or without a count, when it's in the language
/// of an Audio Track, as a Forced Text Track translates what that language doesn't cover.
fn video_text_track(
    stream: &ffprobe::Stream,
    video_duration: Duration,
    audio_tracks: &[AudioTrack],
) -> Option<TextTrack> {
    let title = Title::parse(stream.title());
    let language = title.language(stream.language());
    let is_sdh = stream.is_sdh() || title.says_sdh(language.as_deref());
    let is_forced = title.says_forced().unwrap_or_else(|| {
        stream.is_forced()
            && has_few_lines(stream.line_count(), video_duration)
                .unwrap_or_else(|| is_in_an_audio_language(language.as_deref(), audio_tracks))
    });

    Some(TextTrack {
        stream_index: stream.index,
        codec: stream.codec()?.to_owned(),
        language,
        title: stream.title().map(str::to_owned),
        is_default: stream.is_default(),
        is_forced,
        is_sdh,
    })
}

/// Returns whether a Text Track has fewer lines per minute of its video than a full one has, or
/// None without a count.
fn has_few_lines(line_count: Option<i64>, video_duration: Duration) -> Option<bool> {
    // Counts and durations are far below the 2^52 a float holds exactly
    #[expect(clippy::cast_precision_loss)]
    let line_count = line_count? as f64;
    let minutes = video_duration.as_secs_f64() / 60.0;
    Some(line_count / minutes < FULL_TRACK_MIN_LINES_PER_MINUTE)
}

/// Returns whether a Text Track in this language is in the language of one of the Audio Tracks. An
/// unknown language could be any, so it is.
fn is_in_an_audio_language(language: Option<&str>, audio_tracks: &[AudioTrack]) -> bool {
    let Some(language) = language else {
        return true;
    };
    audio_tracks.iter().any(|track| {
        track
            .language
            .as_deref()
            .is_none_or(|audio_language| same_language(audio_language, language))
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Returns what a video of 90 minutes holds, from what ffprobe says of its streams, without
    /// the Keyframes, which only reading the file itself gives.
    fn contents(streams: serde_json::Value) -> anyhow::Result<VideoContents> {
        let probe = probe_of(streams);
        Ok(PlayableVideo::of(probe)?.contents(Timeline {
            duration: Duration::from_mins(90),
            keyframes: Vec::new(),
        }))
    }

    /// Returns what ffprobe says of a video of 90 minutes with these streams.
    fn probe_of(streams: serde_json::Value) -> Probe {
        let mut probe = json!({
            "format": {"format_name": "matroska,webm", "duration": "5400.000000", "size": "4050000000"},
        });
        probe["streams"] = streams;
        serde_json::from_value(probe).unwrap()
    }

    /// Returns what ffprobe says of a 4K HEVC stream, with the extra fields.
    fn video(index: i32, extra: serde_json::Value) -> serde_json::Value {
        let stream = json!({
            "index": index, "codec_type": "video", "codec_name": "hevc", "width": 3840, "height": 2160,
        });
        with(stream, extra)
    }

    /// Returns what ffprobe says of an E-AC-3 stream, with the extra fields.
    fn audio(index: i32, extra: serde_json::Value) -> serde_json::Value {
        let stream = json!({"index": index, "codec_type": "audio", "codec_name": "eac3"});
        with(stream, extra)
    }

    /// Returns what ffprobe says of an SRT stream, with the extra fields.
    fn subtitle(index: i32, extra: serde_json::Value) -> serde_json::Value {
        let stream = json!({"index": index, "codec_type": "subtitle", "codec_name": "subrip"});
        with(stream, extra)
    }

    /// Returns the Text Tracks of a Subtitle File with this label, of a video of 90 minutes, from
    /// what ffprobe says of its streams.
    fn subtitle_file(label: &str, streams: serde_json::Value) -> anyhow::Result<Vec<TextTrack>> {
        let mut probe = json!({"format": {"format_name": "srt"}});
        probe["streams"] = streams;
        subtitle_file_tracks(
            &serde_json::from_value(probe).unwrap(),
            label,
            Duration::from_mins(90),
        )
    }

    /// Returns the stream with the extra fields, which replace its own.
    fn with(mut stream: serde_json::Value, extra: serde_json::Value) -> serde_json::Value {
        if let (Some(fields), serde_json::Value::Object(extra)) = (stream.as_object_mut(), extra) {
            fields.extend(extra);
        }
        stream
    }

    #[test]
    fn names_the_definition_of_pictures_even_without_their_black_bars() {
        for (width, height, definition) in [
            (640, 480, Definition::Sd),
            (1024, 576, Definition::Sd),
            (1280, 536, Definition::Hd720),
            (960, 720, Definition::Hd720),
            (1920, 800, Definition::Hd1080),
            (2560, 1440, Definition::Hd1080),
            (3840, 1600, Definition::Uhd4k),
            // Taller than wide
            (480, 854, Definition::Sd),
            (1080, 1920, Definition::Hd1080),
            (2160, 3840, Definition::Uhd4k),
        ] {
            assert_eq!(
                Definition::of_size(width, height),
                definition,
                "{width}x{height}"
            );
        }
    }

    #[test]
    fn reads_the_format_duration_and_bit_rate() {
        let contents = contents(json!([video(0, json!({}))])).unwrap();

        assert_eq!(contents.format, "matroska,webm");
        assert_eq!(contents.duration, Duration::from_mins(90));
        // From the size and duration
        assert_eq!(contents.bit_rate, 6_000_000);
    }

    #[test]
    fn reads_what_a_player_needs_of_a_video_track() {
        let contents = contents(json!([video(
            0,
            json!({
                "profile": "Main 10", "level": 153, "avg_frame_rate": "24000/1001",
                "pix_fmt": "yuv420p10le", "color_transfer": "smpte2084",
                "disposition": {"default": 1}, "tags": {"BPS": "45000000"},
            })
        )]))
        .unwrap();

        let track = &contents.video_tracks[0];
        assert_eq!(track.codec, "hevc");
        assert_eq!(track.profile.as_deref(), Some("Main 10"));
        assert_eq!(track.level, Some(153));
        assert_eq!((track.width, track.height), (3840, 2160));
        assert!((track.frame_rate.unwrap() - 23.976).abs() < 0.001);
        assert_eq!(track.bit_rate, Some(45_000_000));
        assert_eq!(track.bit_depth, Some(10));
        assert_eq!(track.hdr_format, Some(HdrFormat::Hdr10));
        assert!(track.is_default);
    }

    #[test]
    fn tells_what_a_dolby_vision_video_shows_without_dolby_vision() {
        let dolby_vision = |compatibility: i32| {
            json!({"side_data_list": [{
                "side_data_type": "DOVI configuration record",
                "dv_profile": 8, "dv_bl_signal_compatibility_id": compatibility,
            }], "color_transfer": "smpte2084"})
        };
        let formats = [
            (dolby_vision(1), Some(HdrFormat::DolbyVisionHdr10)),
            (dolby_vision(4), Some(HdrFormat::DolbyVisionHlg)),
            (dolby_vision(2), Some(HdrFormat::DolbyVisionSdr)),
            (dolby_vision(0), Some(HdrFormat::DolbyVision)),
            (
                json!({"color_transfer": "arib-std-b67"}),
                Some(HdrFormat::Hlg),
            ),
            (json!({"color_transfer": "bt709"}), None),
        ];

        for (stream, format) in formats {
            let contents = contents(json!([video(0, stream)])).unwrap();
            assert_eq!(contents.video_tracks[0].hdr_format, format);
        }
    }

    #[test]
    fn leaves_out_cover_art_and_streams_it_can_not_show() {
        let contents = contents(json!([
            video(
                0,
                json!({"disposition": {"attached_pic": 1}, "codec_name": "mjpeg"})
            ),
            video(1, json!({})),
            video(2, json!({"width": 0})),
            video(3, json!({"codec_name": null})),
        ]))
        .unwrap();

        let indexes: Vec<i32> = contents
            .video_tracks
            .iter()
            .map(|track| track.stream_index)
            .collect();
        assert_eq!(indexes, [1]);
    }

    #[test]
    fn plays_the_video_track_the_file_marks_default() {
        let contents = contents(json!([
            video(0, json!({})),
            video(1, json!({"disposition": {"default": 1}})),
        ]))
        .unwrap();

        let track = default_video_track(&contents.video_tracks).unwrap();

        assert_eq!(track.stream_index, 1);
    }

    #[test]
    fn plays_the_first_video_track_when_the_file_marks_none() {
        let contents = contents(json!([
            video(
                0,
                json!({"disposition": {"attached_pic": 1}, "codec_name": "mjpeg"})
            ),
            video(1, json!({})),
            video(2, json!({})),
        ]))
        .unwrap();

        let track = default_video_track(&contents.video_tracks).unwrap();

        // Cover art is no Video Track, so the first one is the second stream
        assert_eq!(track.stream_index, 1);
    }

    #[test]
    fn corrects_the_audio_tracks_with_their_titles() {
        let contents = contents(json!([
            video(0, json!({})),
            audio(
                1,
                json!({"channels": 6, "tags": {"language": "fre", "title": "Français VFQ"}})
            ),
            audio(2, json!({"tags": {"title": "English"}})),
            audio(
                3,
                json!({"disposition": {"comment": 1}, "tags": {"language": "eng"}})
            ),
            audio(
                4,
                json!({"tags": {"language": "eng", "title": "Audio Description"}})
            ),
            audio(5, json!({"disposition": {"visual_impaired": 1}})),
        ]))
        .unwrap();

        let tracks = &contents.audio_tracks;
        assert_eq!(tracks[0].language.as_deref(), Some("fr-CA"));
        assert_eq!(tracks[0].title.as_deref(), Some("Français VFQ"));
        assert_eq!(tracks[0].channels, Some(6));
        assert_eq!(tracks[1].language.as_deref(), Some("en"));
        assert!(tracks[2].is_commentary && !tracks[2].is_audio_description);
        assert!(tracks[3].is_audio_description);
        assert!(tracks[4].is_audio_description);
        assert_eq!(tracks[4].language, None);
    }

    #[test]
    fn reads_what_a_player_needs_of_a_text_track() {
        let contents = contents(json!([
            video(0, json!({})),
            subtitle(
                1,
                json!({
                    "disposition": {"default": 1, "hearing_impaired": 1},
                    "tags": {"language": "eng", "title": "English"},
                })
            ),
            subtitle(2, json!({"codec_name": "hdmv_pgs_subtitle"})),
            subtitle(3, json!({"codec_name": null})),
        ]))
        .unwrap();

        let tracks = &contents.text_tracks;
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].stream_index, 1);
        assert_eq!(tracks[0].codec, "subrip");
        assert_eq!(tracks[0].language.as_deref(), Some("en"));
        assert_eq!(tracks[0].title.as_deref(), Some("English"));
        assert!(tracks[0].is_default && tracks[0].is_sdh && !tracks[0].is_forced);
        // Pictures are kept, though few Players show them
        assert_eq!(tracks[1].codec, "hdmv_pgs_subtitle");
        assert_eq!(tracks[1].language, None);
    }

    #[test]
    fn corrects_the_text_tracks_with_their_titles() {
        let contents = contents(json!([
            video(0, json!({})),
            subtitle(1, json!({"tags": {"language": "fre", "title": "VFQ"}})),
            subtitle(2, json!({"tags": {"title": "English SDH"}})),
            subtitle(3, json!({"tags": {"language": "eng", "title": "Forced"}})),
            subtitle(
                4,
                json!({"disposition": {"forced": 1}, "tags": {"language": "fre", "title": "Full"}})
            ),
            subtitle(
                5,
                json!({"tags": {"language": "eng", "title": "Signs.of.Thaw.2005.1080p.BluRay.x264-GROUP"}})
            ),
        ]))
        .unwrap();

        let tracks = &contents.text_tracks;
        assert_eq!(tracks[0].language.as_deref(), Some("fr-CA"));
        assert_eq!(tracks[1].language.as_deref(), Some("en"));
        assert!(tracks[1].is_sdh);
        assert!(tracks[2].is_forced);
        assert!(!tracks[3].is_forced);
        // A release's name says nothing of its track, though it has the word Signs
        assert!(!tracks[4].is_forced);
    }

    #[test]
    fn checks_a_track_flagged_forced_against_its_line_count() {
        // Over 90 minutes, 100 lines is about 1 a minute, and 1 200 lines about 13
        let contents = contents(json!([
            video(0, json!({})),
            audio(1, json!({"tags": {"language": "eng"}})),
            subtitle(
                2,
                json!({"disposition": {"forced": 1}, "tags": {"language": "eng", "NUMBER_OF_FRAMES-eng": "100"}})
            ),
            subtitle(
                3,
                json!({"disposition": {"forced": 1}, "tags": {"language": "eng", "NUMBER_OF_FRAMES": "1200"}})
            ),
            subtitle(
                4,
                json!({"tags": {"language": "eng", "title": "Forced", "NUMBER_OF_FRAMES": "1200"}})
            ),
            subtitle(
                5,
                json!({"tags": {"language": "eng", "NUMBER_OF_FRAMES": "100"}})
            ),
        ]))
        .unwrap();

        let forced: Vec<bool> = contents
            .text_tracks
            .iter()
            .map(|track| track.is_forced)
            .collect();
        assert_eq!(forced, [true, false, true, false]);
    }

    #[test]
    fn keeps_a_track_flagged_forced_in_another_written_form_of_the_audio_language() {
        let contents = contents(json!([
            video(0, json!({})),
            audio(1, json!({"tags": {"language": "nob"}})),
            subtitle(
                2,
                json!({"disposition": {"forced": 1}, "tags": {"language": "nor"}})
            ),
        ]))
        .unwrap();

        assert!(contents.text_tracks[0].is_forced);
    }

    #[test]
    fn checks_a_track_flagged_forced_without_a_count_against_the_audio_languages() {
        let flagged = |language: Option<&str>| json!({"disposition": {"forced": 1}, "tags": {"language": language}});
        let contents = contents(json!([
            video(0, json!({})),
            audio(1, json!({"tags": {"language": "fre", "title": "VFQ"}})),
            subtitle(2, flagged(Some("fre"))),
            subtitle(3, flagged(Some("eng"))),
            subtitle(4, json!({"disposition": {"forced": 1}})),
        ]))
        .unwrap();

        let forced: Vec<bool> = contents
            .text_tracks
            .iter()
            .map(|track| track.is_forced)
            .collect();
        assert_eq!(forced, [true, false, true]);
    }

    #[test]
    fn corrects_the_text_tracks_of_a_subtitle_file_with_its_label() {
        let tracks = subtitle_file("pt-BR", json!([subtitle(0, json!({}))])).unwrap();
        assert_eq!(tracks[0].language.as_deref(), Some("pt-BR"));
        assert_eq!(tracks[0].title.as_deref(), Some("pt-BR"));
        assert!(!tracks[0].is_forced && !tracks[0].is_sdh);

        let tracks = subtitle_file("en.sdh", json!([subtitle(0, json!({}))])).unwrap();
        assert!(tracks[0].is_sdh);
        let tracks = subtitle_file("hi", json!([subtitle(0, json!({}))])).unwrap();
        assert_eq!(tracks[0].language.as_deref(), Some("hi"));
        assert!(!tracks[0].is_sdh);

        let tracks = subtitle_file("", json!([subtitle(0, json!({}))])).unwrap();
        assert_eq!(
            (tracks[0].language.as_deref(), tracks[0].title.as_deref()),
            (None, None)
        );
    }

    #[test]
    fn checks_a_subtitle_file_named_forced_against_its_line_count() {
        let forced = |label: &str, lines: &str| {
            let streams = json!([subtitle(0, json!({"nb_read_packets": lines}))]);
            subtitle_file(label, streams).unwrap()[0].is_forced
        };

        assert!(forced("en.forced", "100"));
        assert!(!forced("en.forced", "1200"));
        assert!(!forced("en.forced.full", "100"));
        assert!(!forced("en", "100"));
    }

    #[test]
    fn reads_every_subtitle_stream_of_a_subtitle_file() {
        let tracks = subtitle_file(
            "",
            json!([
                subtitle(
                    0,
                    json!({"codec_name": "dvd_subtitle", "tags": {"language": "eng"}})
                ),
                subtitle(
                    1,
                    json!({"codec_name": "dvd_subtitle", "tags": {"language": "fre"}})
                ),
            ]),
        )
        .unwrap();

        let languages: Vec<Option<&str>> = tracks
            .iter()
            .map(|track| track.language.as_deref())
            .collect();
        assert_eq!(languages, [Some("en"), Some("fr")]);
    }

    #[test]
    fn fails_a_subtitle_file_without_a_subtitle_stream() {
        let error = subtitle_file("en", json!([video(0, json!({}))])).unwrap_err();

        assert!(error.to_string().contains("no subtitle stream"));
    }

    #[test]
    fn fails_a_file_no_player_could_play() {
        let without_video = contents(json!([audio(0, json!({}))])).unwrap_err();
        assert!(without_video.to_string().contains("no video stream"));

        let in_another_format: Probe = serde_json::from_value(json!({
            "format": {"format_name": "mpegts", "duration": "60.000000", "size": "1000"},
            "streams": [video(0, json!({}))],
        }))
        .unwrap();
        let in_another_format = PlayableVideo::of(in_another_format).unwrap_err();
        assert!(in_another_format.to_string().contains("mpegts"));
    }

    #[test]
    fn gives_a_bit_rate_of_at_least_1() {
        assert_eq!(bit_rate(1_000, Duration::from_secs(2)), 4_000);
        assert_eq!(bit_rate(1, Duration::from_hours(1)), 1);
    }
}
