//! The Qualities a Media File offers: its Original when devices decode it, and the H.264 version
//! WatchClub re-encodes while someone plays it.
//!
//! Each Quality says what the master playlist tells players about it, so they pick one for their
//! device and connection, and what ffmpeg makes it with.

use super::{runs::AUDIO_BIT_RATE, store::VideoTrack, stream_path::QualityName};
use crate::domain::library::tracks::HdrFormat;

/// The tallest H.264 Quality WatchClub re-encodes: a taller Original only plays as it is
const MAX_ENCODED_HEIGHT: i32 = 1080;

/// The bit rate of a re-encoded Quality, as in the Phoenix app: twice the Original's, so that it
/// keeps its detail, between these bounds
const MIN_ENCODED_BIT_RATE: i64 = 3_500_000;
const MAX_ENCODED_BIT_RATE: i64 = 6_500_000;

/// What a Matroska file that states no bit rate for its video counts as, in bits per second
const DEFAULT_SOURCE_BIT_RATE: i64 = 2_500_000;

/// The H.264 profiles WatchClub can name in RFC 6381, with the profile and constraint bytes of
/// each. A video in another profile plays with no codecs named, as an HEVC or AV1 one does
const H264_PROFILES: [(&str, &str); 4] = [
    ("Constrained Baseline", "42e0"),
    ("Baseline", "4200"),
    ("Main", "4d40"),
    ("High", "6400"),
];

/// The H.264 levels a re-encoded Quality can need, as (level, the most macroblocks per frame, the
/// most per second). They start at 3.1, which holds the VBV buffer of the highest bit rate above
const H264_LEVELS: [(i32, i64, i64); 10] = [
    (31, 3_600, 108_000),
    (32, 5_120, 216_000),
    (40, 8_192, 245_760),
    (42, 8_704, 522_240),
    (50, 22_080, 589_824),
    (51, 36_864, 983_040),
    (52, 36_864, 2_073_600),
    (60, 139_264, 4_177_920),
    (61, 139_264, 8_355_840),
    (62, 139_264, 16_711_680),
];

/// A Quality the Player can play, as the master playlist lists it and ffmpeg makes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Quality {
    /// What its URLs call it: `original`, or a height such as `720p`
    pub(super) name: QualityName,
    pub(super) width: i32,
    pub(super) height: i32,
    /// Its RFC 6381 codecs, such as `avc1.640028`, or None when WatchClub can't name the Original's
    pub(super) codecs: Option<String>,
    /// What its video and audio need together, in bits per second
    pub(super) bandwidth: i64,
    pub(super) video: VideoOutput,
}

/// What ffmpeg makes a Quality's video with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum VideoOutput {
    /// The file's own video, copied
    Copy,
    /// The video re-encoded in H.264
    Encode(EncodedVideo),
}

/// The H.264 video a run encodes, for the devices and connections that the Original is too much
/// for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct EncodedVideo {
    pub(super) width: i32,
    pub(super) height: i32,
    /// In bits per second
    pub(super) bit_rate: i64,
    /// Such as 40 for level 4.0
    pub(super) level: i32,
}

/// Returns the Qualities of a Media File's video, the best first: its Original when devices decode
/// it, and an H.264 Quality at its height, up to 1080p, when they don't.
///
/// A file always offers at least one Quality, so that every video plays somewhere. The lower
/// Qualities of a tall Original come later.
pub(super) fn qualities(video_track: &VideoTrack, file_bit_rate: i64) -> Vec<Quality> {
    let mut qualities = Vec::new();

    let original = playable_original(video_track);
    if let Some(original) = &original {
        qualities.push(Quality {
            name: QualityName::Original,
            width: video_track.width,
            height: video_track.height,
            codecs: original.codecs.clone(),
            bandwidth: source_bit_rate(video_track, file_bit_rate) + AUDIO_BIT_RATE,
            video: VideoOutput::Copy,
        });
    }

    // Devices that don't decode the Original need H.264: the one Quality every player reads
    let plays_as_h264 = original.is_some() && video_track.codec == "h264";
    if !plays_as_h264 {
        let height = video_track.height.min(MAX_ENCODED_HEIGHT);
        qualities.push(encoded(video_track, file_bit_rate, height));
    }

    qualities
}

/// Returns the H.264 Quality that re-encodes the video at this height.
fn encoded(video_track: &VideoTrack, file_bit_rate: i64, height: i32) -> Quality {
    let width = scaled_width(video_track, height);
    let bit_rate = source_bit_rate(video_track, file_bit_rate)
        .saturating_mul(2)
        .clamp(MIN_ENCODED_BIT_RATE, MAX_ENCODED_BIT_RATE);
    let level = h264_level(width, height, video_track.frame_rate);

    Quality {
        name: QualityName::Height(height),
        width,
        height,
        codecs: Some(format!("avc1.6400{level:02x}")),
        bandwidth: bit_rate + AUDIO_BIT_RATE,
        video: VideoOutput::Encode(EncodedVideo {
            width,
            height,
            bit_rate,
            level,
        }),
    }
}

/// The Original of a video that devices decode, which the Player offers as it is.
struct PlayableOriginal {
    /// Its RFC 6381 codecs, or None when WatchClub can't name them, which players then read from
    /// its first segment
    codecs: Option<String>,
}

/// Returns the Original as the Player offers it, or None when no browser or TV decodes it: a
/// format such as MPEG-2, 10-bit H.264, or a Dolby Vision video without a fallback.
fn playable_original(video_track: &VideoTrack) -> Option<PlayableOriginal> {
    let profile = video_track.profile.as_deref().unwrap_or_default();
    match video_track.codec.as_str() {
        // 10-bit H.264, which Blu-ray rips and anime releases use, decodes almost nowhere
        "h264" if video_track.bit_depth.is_none_or(|depth| depth <= 8) => {
            let profile_bytes = H264_PROFILES
                .iter()
                .find(|(name, _)| *name == profile)
                .map(|(_, bytes)| *bytes);
            // Players read a profile or a level WatchClub can't name from the first segment
            let codecs = profile_bytes
                .zip(video_track.level)
                .map(|(bytes, level)| format!("avc1.{bytes}{level:02x}"));
            Some(PlayableOriginal { codecs })
        }
        "hevc" => {
            let hdr_fallback = matches!(
                video_track.hdr_format,
                None | Some(HdrFormat::Hdr10 | HdrFormat::Hlg),
            );
            if !hdr_fallback {
                return None;
            }
            let (profile_id, compatibility) = match profile {
                "Main" => (1, 6),
                "Main 10" => (2, 4),
                _ => return None,
            };
            let codecs = video_track
                .level
                .map(|level| format!("hvc1.{profile_id}.{compatibility}.L{level}.B0"));
            Some(PlayableOriginal { codecs })
        }
        // AV1's codecs name its level and bit depth, which ffprobe doesn't give: players read them
        // from the first segment
        "av1" => Some(PlayableOriginal { codecs: None }),
        _ => None,
    }
}

/// Returns the bit rate the video plays at, in bits per second: its own, else its file's, which
/// counts its audio and subtitles too, else what an average film takes.
fn source_bit_rate(video_track: &VideoTrack, file_bit_rate: i64) -> i64 {
    video_track
        .bit_rate
        .filter(|bit_rate| *bit_rate > 0)
        .or(Some(file_bit_rate).filter(|bit_rate| *bit_rate > 0))
        .unwrap_or(DEFAULT_SOURCE_BIT_RATE)
}

/// Returns the width that keeps the video's shape at this height, rounded to an even number, which
/// H.264 needs.
fn scaled_width(video_track: &VideoTrack, height: i32) -> i32 {
    let source_height = i64::from(video_track.height.max(1));
    let width =
        (i64::from(video_track.width) * i64::from(height) + source_height / 2) / source_height;
    let width = i32::try_from(width).unwrap_or(video_track.width);
    width + width % 2
}

/// Returns the H.264 level that holds this many macroblocks at this frame rate, such as 40 for
/// level 4.0, and the highest level for a video above them all.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a frame rate is far below 2^31, and never NaN here"
)]
fn h264_level(width: i32, height: i32, frame_rate: Option<f64>) -> i32 {
    let macroblocks = i64::from((width + 15) / 16) * i64::from((height + 15) / 16);
    // A variable frame rate peaks above its average, and an unknown one counts as the highest
    let frames_per_second = frame_rate.unwrap_or(60.0).clamp(1.0, 1000.0).ceil() as i64;
    let macroblocks_per_second = macroblocks * frames_per_second;

    H264_LEVELS
        .iter()
        .find(|(_, max_macroblocks, max_per_second)| {
            macroblocks <= *max_macroblocks && macroblocks_per_second <= *max_per_second
        })
        .map_or(H264_LEVELS[H264_LEVELS.len() - 1].0, |(level, _, _)| *level)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::playback::stream_path::TrackId;

    fn video_track(codec: &str, profile: Option<&str>, height: i32) -> VideoTrack {
        VideoTrack {
            id: TrackId::new(uuid::Uuid::from_u128(1)),
            stream_index: 0,
            codec: codec.to_owned(),
            profile: profile.map(ToOwned::to_owned),
            level: Some(40),
            width: height * 16 / 9,
            height,
            frame_rate: Some(24.0),
            bit_rate: Some(4_000_000),
            bit_depth: Some(8),
            hdr_format: None,
        }
    }

    #[test]
    fn copies_an_h264_video() {
        let qualities = qualities(&video_track("h264", Some("High"), 1080), 5_000_000);

        assert_eq!(qualities.len(), 1);
        assert_eq!(qualities[0].name, QualityName::Original);
        assert_eq!(qualities[0].codecs.as_deref(), Some("avc1.640028"));
        assert_eq!(qualities[0].video, VideoOutput::Copy);
    }

    #[test]
    fn re_encodes_a_video_that_isnt_h264() {
        let qualities = qualities(&video_track("hevc", Some("Main 10"), 720), 5_000_000);

        assert_eq!(qualities.len(), 2);
        assert_eq!(qualities[0].name, QualityName::Original);
        assert_eq!(qualities[0].codecs.as_deref(), Some("hvc1.2.4.L40.B0"));
        assert_eq!(qualities[1].name, QualityName::Height(720));
    }

    #[test]
    fn re_encodes_a_video_no_player_decodes() {
        let qualities = qualities(&video_track("mpeg2video", Some("Main"), 576), 5_000_000);

        assert_eq!(qualities.len(), 1);
        assert_eq!(qualities[0].name, QualityName::Height(576));
    }

    #[test]
    fn re_encodes_a_tall_original_up_to_1080p() {
        let qualities = qualities(&video_track("hevc", Some("Main"), 2160), 20_000_000);

        assert_eq!(qualities[1].name, QualityName::Height(1080));
        assert_eq!(qualities[1].width, 1920);
    }

    #[test]
    fn copies_an_h264_video_whose_codecs_it_cant_name() {
        // A profile or a level WatchClub doesn't know: players read the codecs from the first
        // segment, as they do for AV1
        let qualities = qualities(&video_track("h264", Some("High 4:2:2"), 1080), 5_000_000);

        assert_eq!(qualities.len(), 1);
        assert_eq!(qualities[0].name, QualityName::Original);
        assert_eq!(qualities[0].codecs, None);
    }

    #[test]
    fn re_encodes_ten_bit_h264() {
        let mut track = video_track("h264", Some("High 10"), 720);
        track.bit_depth = Some(10);

        let qualities = qualities(&track, 5_000_000);

        assert_eq!(qualities.len(), 1);
        assert_eq!(qualities[0].name, QualityName::Height(720));
    }
}
