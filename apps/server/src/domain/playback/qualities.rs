//! The Qualities a Media File offers: its Original when devices decode it, the H.264 version
//! WatchClub re-encodes at its height, and the lower Qualities for slow connections.
//!
//! Each Quality says what the master playlist tells players about it, so they pick one for their
//! device and connection, and what ffmpeg makes it with.

use super::{
    audio,
    bit_rates::{self, BitRates},
    store::{MediaFileVideo, VideoTrack},
    stream_path::QualityName,
};
use crate::domain::library::tracks::HdrFormat;

/// The tallest H.264 Quality WatchClub re-encodes: a taller Original only plays as it is
const MAX_ENCODED_HEIGHT: i32 = 1080;

/// The lower Qualities, the tallest first: a height, and the bit rate its video targets. Each one
/// takes half of the one above, as the Phoenix app's 480p and 720p rungs do
const LOWER_QUALITIES: [(i32, i64); 3] = [(1080, 5_600_000), (720, 2_800_000), (480, 1_400_000)];

/// The bit rate the Quality at the Original's height targets, as in the Phoenix app: twice the
/// Original's, so that it keeps its detail, between these bounds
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
    /// What its video and the audio it plays with need of a connection together
    pub(super) bandwidth: BitRates,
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
    /// What ffmpeg encodes it at: the average is the bit rate it targets, and the peak the cap a
    /// segment can reach
    pub(super) bit_rates: BitRates,
    /// Such as 40 for level 4.0
    pub(super) level: i32,
}

/// Returns the Qualities of a Media File's video, the best first: its Original when devices decode
/// it, an H.264 Quality at its height, up to 1080p, when they don't, and the lower Qualities a
/// player switches down to on a slow connection.
///
/// A file always offers at least one Quality, so that every video plays somewhere.
pub(super) fn qualities(video: &MediaFileVideo) -> Vec<Quality> {
    let video_track = &video.video_track;
    let mut qualities = Vec::new();

    let original = playable_original(video_track);
    if let Some(original) = &original {
        qualities.push(Quality {
            name: QualityName::Original,
            width: video_track.width,
            height: video_track.height,
            codecs: original.codecs.clone(),
            bandwidth: original_bit_rates(video).plus(BitRates::steady(audio::BIT_RATE)),
            video: VideoOutput::Copy,
        });
    }

    // Devices that don't decode the Original need H.264: the one Quality every player reads. It
    // keeps the Original's height, up to 1080p, and twice its bit rate keeps its detail
    let plays_as_h264 = original.is_some() && video_track.codec == "h264";
    let tallest_h264_height = if plays_as_h264 {
        video_track.height
    } else {
        let height = video_track.height.min(MAX_ENCODED_HEIGHT);
        let bit_rate = source_bit_rate(video_track, video.bit_rate)
            .saturating_mul(2)
            .clamp(MIN_ENCODED_BIT_RATE, MAX_ENCODED_BIT_RATE);
        qualities.push(encoded(video_track, height, bit_rate));
        height
    };

    // The lower Qualities, which a player switches down to when its connection slows
    for (height, bit_rate) in LOWER_QUALITIES {
        if height < tallest_h264_height {
            qualities.push(encoded(video_track, height, bit_rate));
        }
    }

    qualities
}

/// Returns the H.264 Quality that re-encodes the video at this height, targeting this bit rate.
fn encoded(video_track: &VideoTrack, height: i32, target_bit_rate: i64) -> Quality {
    let width = scaled_width(video_track, height);
    let level = h264_level(width, height, video_track.frame_rate);
    let bit_rates = BitRates::encoded(target_bit_rate);

    Quality {
        name: QualityName::Height(height),
        width,
        height,
        codecs: Some(format!("avc1.6400{level:02x}")),
        bandwidth: bit_rates.plus(BitRates::steady(audio::BIT_RATE)),
        video: VideoOutput::Encode(EncodedVideo {
            width,
            height,
            bit_rates,
            level,
        }),
    }
}

/// Returns what the Original needs of a connection: measured from the bytes of video its Keyframes
/// hold, or the bit rate its file states when they hold none.
fn original_bit_rates(video: &MediaFileVideo) -> BitRates {
    bit_rates::of_original(&video.keyframe_times, &video.keyframe_bytes, video.duration)
        .unwrap_or_else(|| BitRates::steady(source_bit_rate(&video.video_track, video.bit_rate)))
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
    use std::{path::PathBuf, time::Duration};

    use super::*;
    use crate::domain::playback::stream_path::TrackId;

    /// How many bytes of video a 6-second Keyframe holds at 5 Mbit/s
    const BYTES_AT_FIVE_MEGABITS: i64 = 5_000_000 * 6 / 8;

    /// A Media File of a minute, with a Keyframe every 6 seconds, whose video plays at 5 Mbit/s.
    fn video(codec: &str, profile: Option<&str>, height: i32) -> MediaFileVideo {
        MediaFileVideo {
            path: PathBuf::from("/movies/film.mkv"),
            duration: Duration::from_secs(60),
            bit_rate: 5_000_000,
            keyframe_times: (0..10).map(|number| f64::from(number) * 6.0).collect(),
            keyframe_bytes: vec![BYTES_AT_FIVE_MEGABITS; 10],
            video_track: video_track(codec, profile, height),
            audio_tracks: Vec::new(),
            text_track_choices: Vec::new(),
            original_language: None,
        }
    }

    /// What each Quality is called, the best first.
    fn names(qualities: &[Quality]) -> Vec<QualityName> {
        qualities.iter().map(|quality| quality.name).collect()
    }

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
        let qualities = qualities(&video("h264", Some("High"), 1080));

        assert_eq!(qualities[0].name, QualityName::Original);
        assert_eq!(qualities[0].codecs.as_deref(), Some("avc1.640028"));
        assert_eq!(qualities[0].video, VideoOutput::Copy);
    }

    #[test]
    fn re_encodes_a_video_that_isnt_h264() {
        let qualities = qualities(&video("hevc", Some("Main 10"), 720));

        assert_eq!(qualities[0].name, QualityName::Original);
        assert_eq!(qualities[0].codecs.as_deref(), Some("hvc1.2.4.L40.B0"));
        assert_eq!(qualities[1].name, QualityName::Height(720));
    }

    #[test]
    fn re_encodes_a_video_no_player_decodes() {
        let qualities = qualities(&video("mpeg2video", Some("Main"), 576));

        // A 576p file plays at 576p and 480p, and its MPEG-2 video nowhere
        assert_eq!(
            names(&qualities),
            [QualityName::Height(576), QualityName::Height(480),]
        );
    }

    #[test]
    fn re_encodes_a_tall_original_up_to_1080p() {
        let qualities = qualities(&video("hevc", Some("Main"), 2160));

        assert_eq!(
            names(&qualities),
            [
                QualityName::Original,
                QualityName::Height(1080),
                QualityName::Height(720),
                QualityName::Height(480),
            ]
        );
        assert_eq!(qualities[1].width, 1920);
    }

    #[test]
    fn offers_the_lower_qualities_below_the_original() {
        let qualities = qualities(&video("h264", Some("High"), 1080));

        assert_eq!(
            names(&qualities),
            [
                QualityName::Original,
                QualityName::Height(720),
                QualityName::Height(480),
            ]
        );
        // Each one targets half the bit rate of the one above it, and its segments can reach a
        // fifth above that
        assert_eq!(qualities[1].bandwidth.average, 2_800_000 + audio::BIT_RATE);
        assert_eq!(qualities[2].bandwidth.average, 1_400_000 + audio::BIT_RATE);
        assert_eq!(qualities[1].bandwidth.peak, 3_360_000 + audio::BIT_RATE);
    }

    #[test]
    fn offers_no_quality_above_the_original() {
        let qualities = qualities(&video("hevc", Some("Main"), 480));

        // Its own height is already the lowest Quality, so it's the only one re-encoded
        assert_eq!(
            names(&qualities),
            [QualityName::Original, QualityName::Height(480),]
        );
        // At the Original's height, a Quality keeps its detail: twice the Original's bit rate
        assert_eq!(
            qualities[1].bandwidth.average,
            MAX_ENCODED_BIT_RATE + audio::BIT_RATE
        );
    }

    #[test]
    fn states_what_the_original_needs_of_a_connection() {
        let mut film = video("h264", Some("High"), 1080);
        // A burst of twice the bit rate in the middle, which a player must download in time
        film.keyframe_bytes[5] = BYTES_AT_FIVE_MEGABITS * 2;

        let qualities = qualities(&film);

        assert_eq!(qualities[0].bandwidth.peak, 10_000_000 + audio::BIT_RATE);
        assert_eq!(qualities[0].bandwidth.average, 5_500_000 + audio::BIT_RATE);
    }

    #[test]
    fn states_what_a_file_says_when_its_keyframes_hold_no_bytes() {
        let mut film = video("h264", Some("High"), 1080);
        film.keyframe_bytes = vec![0; film.keyframe_times.len()];

        let qualities = qualities(&film);

        // Its Video Track states 4 Mbit/s
        assert_eq!(qualities[0].bandwidth.peak, 4_000_000 + audio::BIT_RATE);
        assert_eq!(qualities[0].bandwidth.average, 4_000_000 + audio::BIT_RATE);
    }

    #[test]
    fn copies_an_h264_video_whose_codecs_it_cant_name() {
        // A profile or a level WatchClub doesn't know: players read the codecs from the first
        // segment, as they do for AV1
        let qualities = qualities(&video("h264", Some("High 4:2:2"), 1080));

        assert_eq!(qualities[0].name, QualityName::Original);
        assert_eq!(qualities[0].codecs, None);
    }

    #[test]
    fn re_encodes_ten_bit_h264() {
        let mut film = video("h264", Some("High 10"), 720);
        film.video_track.bit_depth = Some(10);

        let qualities = qualities(&film);

        // No device decodes it, so it only plays re-encoded
        assert_eq!(
            names(&qualities),
            [QualityName::Height(720), QualityName::Height(480),]
        );
    }
}
