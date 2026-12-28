//! The Qualities a Media File offers: its Original when devices decode it, the H.264 version
//! WatchClub re-encodes in its Definition, and the lower Qualities for slow connections.
//!
//! A re-encoded Quality is named after a Definition, and its pictures fit in the usual size of that
//! Definition: 720p of a wide film is 1280 pixels wide, and less than 720 high.
//!
//! Each Quality says what the master playlist tells players about it, so they pick one for their
//! device and connection, and what ffmpeg makes it with.

use super::{
    bit_rates::{self, BitRates},
    stream_path::QualityName,
};
use crate::domain::library::{
    media_files::SavedVideo,
    tracks::{Definition, HdrFormat, VideoTrack},
};

/// The sharpest H.264 Quality WatchClub re-encodes: a sharper Original only plays as it is
const MAX_ENCODED_DEFINITION: Definition = Definition::Hd1080;

/// The lower Qualities, the sharpest first: a Definition, and the most its video takes. Each cap is
/// half of the one above, and holds the copies of a heavy Original to a size a slow connection
/// carries
const LOWER_QUALITIES: [(Definition, i64); 3] = [
    (Definition::Hd1080, 5_600_000),
    (Definition::Hd720, 2_800_000),
    (Definition::Sd, 1_400_000),
];

/// What an H.264 copy of a video in another codec takes beside it: HEVC and AV1 hold the same
/// picture in about half the bits
const H264_BIT_RATE_FACTOR: i64 = 2;

/// The bounds every re-encoded Quality's bit rate stays between: a cap, which keeps a heavy 4K
/// Original from making a huge 1080p copy, and a floor, below which x264 blocks a 480p picture
/// apart
const MIN_ENCODED_BIT_RATE: i64 = 150_000;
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
    /// What its URLs call it: `original`, or the size it's re-encoded in, such as `720p`
    pub(super) name: QualityName,
    pub(super) definition: Definition,
    pub(super) width: i32,
    pub(super) height: i32,
    /// Its RFC 6381 codecs, such as `avc1.640028`, or None when WatchClub can't name the Original's
    pub(super) codecs: Option<String>,
    /// What its video needs of a connection, which the master playlist states with the audio it
    /// plays with
    pub(super) bit_rates: BitRates,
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
/// it, an H.264 Quality of its Definition, up to 1080p, unless the Original is H.264 already, and the
/// lower Qualities a player switches down to on a slow connection.
///
/// Every re-encoded Quality scales from what the Original takes, so that a light file never gets a
/// copy heavier than itself.
///
/// A file always offers at least one Quality, so that every video plays somewhere.
pub(super) fn qualities(video: &SavedVideo) -> Vec<Quality> {
    let video_track = &video.video_track.track;
    let original_definition = Definition::of_size(video_track.width, video_track.height);
    let original_bit_rates = original_bit_rates(video);
    let mut qualities = Vec::new();

    let original = playable_original(video_track);
    if let Some(original) = &original {
        qualities.push(Quality {
            name: QualityName::Original,
            definition: original_definition,
            width: video_track.width,
            height: video_track.height,
            codecs: original.codecs.clone(),
            bit_rates: original_bit_rates,
            video: VideoOutput::Copy,
        });
    }

    // What the video takes in H.264 at its own size, which every re-encoded Quality scales from: an
    // H.264 Original already shows it, and a video in another codec takes more
    let plays_as_h264 = original.is_some() && video_track.codec == "h264";
    let h264_bit_rate_at_original_size = if plays_as_h264 {
        original_bit_rates.average
    } else {
        original_bit_rates
            .average
            .saturating_mul(H264_BIT_RATE_FACTOR)
    };

    // Devices that don't decode the Original need H.264: the one Quality every player reads, in the
    // Original's Definition, up to 1080p
    let mut lowest_definition = original_definition;
    if !plays_as_h264 {
        lowest_definition = original_definition.min(MAX_ENCODED_DEFINITION);
        let target_bit_rate =
            h264_bit_rate_at_original_size.clamp(MIN_ENCODED_BIT_RATE, MAX_ENCODED_BIT_RATE);
        qualities.push(encoded(video_track, lowest_definition, target_bit_rate));
    }

    // The lower Qualities, which a player switches down to when its connection slows: the
    // Definitions below those the file already offers, each one taking its share of the pixels
    for (definition, highest_bit_rate) in LOWER_QUALITIES {
        if definition >= lowest_definition {
            continue;
        }

        let target_bit_rate = bit_rate_at_size(
            h264_bit_rate_at_original_size,
            encoded_size(video_track, definition),
            (video_track.width, video_track.height),
        )
        .clamp(MIN_ENCODED_BIT_RATE, highest_bit_rate);
        let lower_quality = encoded(video_track, definition, target_bit_rate);

        // Players pick by bandwidth, so a Quality is worth offering only when it needs less of a
        // connection than every Quality above it, which a light Original can already beat: a
        // copy no lighter than one of those costs a viewer detail, and the server an encode for
        // nothing
        let lightest_so_far = qualities.iter().map(|quality| quality.bit_rates.peak).min();
        if lightest_so_far.is_none_or(|lightest| lower_quality.bit_rates.peak < lightest) {
            qualities.push(lower_quality);
        }
    }

    qualities
}

/// Returns the Qualities of the Media File's video that a Chromecast is offered: those whose codecs the master
/// playlist names. Without them, Google's player takes a video for H.264, and fails on an HEVC or an
/// AV1 one.
pub(super) fn qualities_for_chromecast(video: &SavedVideo) -> Vec<Quality> {
    let mut qualities = qualities(video);
    // Only an H.264 Original can be alone: Google's player is then right about it
    if qualities.iter().any(|quality| quality.codecs.is_some()) {
        qualities.retain(|quality| quality.codecs.is_some());
    }
    qualities
}

/// Returns what a Quality of this width and height takes of the bit rate the video takes in H.264 at
/// the Original's: its share of the pixels.
fn bit_rate_at_size(
    h264_bit_rate_at_original_size: i64,
    (width, height): (i32, i32),
    (original_width, original_height): (i32, i32),
) -> i64 {
    let pixels = i64::from(width) * i64::from(height);
    let original_pixels = i64::from(original_width) * i64::from(original_height);

    h264_bit_rate_at_original_size.saturating_mul(pixels) / original_pixels.max(1)
}

/// Returns the H.264 Quality that re-encodes the video in this Definition, targeting this bit rate.
fn encoded(video_track: &VideoTrack, definition: Definition, target_bit_rate: i64) -> Quality {
    let (width, height) = encoded_size(video_track, definition);
    let level = h264_level(width, height, video_track.frame_rate);
    let bit_rates = BitRates::encoded(target_bit_rate);

    Quality {
        name: QualityName::Encoded(definition),
        definition,
        width,
        height,
        codecs: Some(format!("avc1.6400{level:02x}")),
        bit_rates,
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
fn original_bit_rates(video: &SavedVideo) -> BitRates {
    bit_rates::of_original(&video.keyframes, video.duration).unwrap_or_else(|| {
        BitRates::steady(source_bit_rate(&video.video_track.track, video.bit_rate))
    })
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

/// Returns the width and height of the video re-encoded in this Definition: as large as fits in the
/// Definition's usual size, turned on its side for a video taller than wide, but never larger than
/// the Original. They keep the video's shape, rounded to even numbers, which H.264 needs.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a side is at most the usual one of a Definition, far below 2^31"
)]
fn encoded_size(video_track: &VideoTrack, definition: Definition) -> (i32, i32) {
    let width = f64::from(video_track.width.max(1));
    let height = f64::from(video_track.height.max(1));
    let (usual_width, usual_height) = definition.usual_size();
    let (max_width, max_height) = if width >= height {
        (usual_width, usual_height)
    } else {
        (usual_height, usual_width)
    };

    let scale = (f64::from(max_width) / width)
        .min(f64::from(max_height) / height)
        .min(1.0);
    let to_even = |side: f64| ((side * scale / 2.0).round() as i32 * 2).max(2);
    (to_even(width), to_even(height))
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

    use jiff::Timestamp;

    use super::*;
    use crate::domain::library::{
        media_files::{MediaFileId, SavedVideoTrack, VideoVersion},
        tracks::{Keyframe, TrackId},
    };

    /// How many bytes of video a 6-second Keyframe holds at 5 Mbit/s
    const BYTES_AT_FIVE_MEGABITS: u64 = 5_000_000 * 6 / 8;

    const IN_1080P: QualityName = QualityName::Encoded(Definition::Hd1080);
    const IN_720P: QualityName = QualityName::Encoded(Definition::Hd720);
    const IN_480P: QualityName = QualityName::Encoded(Definition::Sd);

    /// A Media File of a minute, with a Keyframe every 6 seconds, whose video plays at 5 Mbit/s.
    fn video(codec: &str, profile: Option<&str>, height: i32) -> SavedVideo {
        video_at(codec, profile, height, 5_000_000)
    }

    /// A Media File of a minute, with a Keyframe every 6 seconds, whose video holds this bit rate
    /// from end to end.
    fn video_at(codec: &str, profile: Option<&str>, height: i32, bit_rate: i64) -> SavedVideo {
        let bytes = u64::try_from(bit_rate * 6 / 8).unwrap();
        SavedVideo {
            version: VideoVersion {
                media_file_id: MediaFileId::from_bytes([0; 16]),
                size: 1_000_000,
                modified_at: Timestamp::UNIX_EPOCH,
            },
            path: PathBuf::from("/movies/film.mkv"),
            duration: Duration::from_secs(60),
            bit_rate,
            keyframes: (0..10)
                .map(|number| Keyframe {
                    time: Duration::from_secs(number * 6),
                    bytes,
                })
                .collect(),
            video_track: SavedVideoTrack {
                id: TrackId::new(uuid::Uuid::from_u128(1)),
                track: video_track(codec, profile, height),
            },
            audio_tracks: Vec::new(),
            text_tracks: Vec::new(),
            content_id: None,
            original_language: None,
        }
    }

    /// What each Quality is called, the best first.
    fn names(qualities: &[Quality]) -> Vec<QualityName> {
        qualities.iter().map(|quality| quality.name).collect()
    }

    /// The Media File of `video`, with pictures of this size.
    fn video_of_size(
        codec: &str,
        profile: Option<&str>,
        (width, height): (i32, i32),
    ) -> SavedVideo {
        let mut video = video(codec, profile, height);
        video.video_track.track.width = width;
        video
    }

    /// What each Quality is called, with the size of its pictures, the best first.
    fn sizes(qualities: &[Quality]) -> Vec<(QualityName, i32, i32)> {
        qualities
            .iter()
            .map(|quality| (quality.name, quality.width, quality.height))
            .collect()
    }

    fn video_track(codec: &str, profile: Option<&str>, height: i32) -> VideoTrack {
        VideoTrack {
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
            is_default: true,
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
        assert_eq!(qualities[1].name, IN_720P);
    }

    #[test]
    fn re_encodes_a_video_no_player_decodes() {
        let qualities = qualities(&video("mpeg2video", Some("Main"), 720));

        assert_eq!(names(&qualities), [IN_720P, IN_480P]);
    }

    #[test]
    fn fits_a_wide_film_in_the_usual_sizes() {
        let film = video_of_size("h264", Some("High"), (1920, 812));
        let in_4k = video_of_size("hevc", Some("Main"), (3840, 1600));

        // Less than 720 and 480 high, as its Original is less than 1080 high
        assert_eq!(
            sizes(&qualities(&film)),
            [
                (QualityName::Original, 1920, 812),
                (IN_720P, 1280, 542),
                (IN_480P, 854, 362),
            ]
        );
        assert_eq!(
            sizes(&qualities(&in_4k)),
            [
                (QualityName::Original, 3840, 1600),
                (IN_1080P, 1920, 800),
                (IN_720P, 1280, 534),
                (IN_480P, 854, 356),
            ]
        );
    }

    #[test]
    fn keeps_the_shape_of_a_video_that_isnt_wide() {
        let in_4_3 = video_of_size("h264", Some("High"), (1440, 1080));
        let taller_than_wide = video_of_size("h264", Some("High"), (1080, 1920));

        assert_eq!(
            sizes(&qualities(&in_4_3)),
            [
                (QualityName::Original, 1440, 1080),
                (IN_720P, 960, 720),
                (IN_480P, 640, 480),
            ]
        );
        // The usual sizes, on their side
        assert_eq!(
            sizes(&qualities(&taller_than_wide)),
            [
                (QualityName::Original, 1080, 1920),
                (IN_720P, 720, 1280),
                (IN_480P, 480, 854),
            ]
        );
    }

    #[test]
    fn offers_no_definition_twice_but_the_h264_copy_of_the_original() {
        let names_at = |codec, size| names(&qualities(&video_of_size(codec, Some("Main"), size)));

        // 1440p is a large 1080p, and 576p a large SD
        assert_eq!(
            names_at("h264", (2560, 1440)),
            [QualityName::Original, IN_720P, IN_480P]
        );
        assert_eq!(
            names_at("hevc", (2560, 1440)),
            [QualityName::Original, IN_1080P, IN_720P, IN_480P]
        );
        assert_eq!(
            names_at("hevc", (960, 720)),
            [QualityName::Original, IN_720P, IN_480P]
        );
        assert_eq!(names_at("h264", (720, 576)), [QualityName::Original]);
        assert_eq!(names_at("mpeg2video", (720, 576)), [IN_480P]);
    }

    #[test]
    fn never_enlarges_a_small_video() {
        // Its odd sides become even, which H.264 needs
        let small = video_of_size("mpeg2video", Some("Main"), (639, 359));

        assert_eq!(sizes(&qualities(&small)), [(IN_480P, 640, 360)]);
    }

    #[test]
    fn re_encodes_a_4k_original_up_to_1080p() {
        let qualities = qualities(&video("hevc", Some("Main"), 2160));

        assert_eq!(
            names(&qualities),
            [QualityName::Original, IN_1080P, IN_720P, IN_480P,]
        );
        assert_eq!((qualities[1].width, qualities[1].height), (1920, 1080));
    }

    #[test]
    fn offers_the_lower_qualities_below_the_original() {
        let qualities = qualities(&video("h264", Some("High"), 1080));

        assert_eq!(
            names(&qualities),
            [QualityName::Original, IN_720P, IN_480P,]
        );
        // Each one takes its share of the Original's 5 Mbit/s: the pixels of 720p and of 480p
        // against those of 1080p. Its segments can reach a fifth above that
        assert_eq!(qualities[1].bit_rates.average, 2_222_222);
        assert_eq!(qualities[2].bit_rates.average, 988_425);
        assert_eq!(qualities[1].bit_rates.peak, 2_666_666);
    }

    #[test]
    fn holds_the_lower_qualities_of_a_heavy_original_to_their_caps() {
        let qualities = qualities(&video_at("hevc", Some("Main"), 2160, 20_000_000));

        assert_eq!(
            names(&qualities),
            [QualityName::Original, IN_1080P, IN_720P, IN_480P,]
        );
        // Twice 20 Mbit/s at 1080p, and the shares of 720p and 480p, all far above their bounds
        assert_eq!(qualities[1].bit_rates.average, MAX_ENCODED_BIT_RATE);
        assert_eq!(qualities[2].bit_rates.average, 2_800_000);
        assert_eq!(qualities[3].bit_rates.average, 1_400_000);
    }

    #[test]
    fn scales_the_qualities_of_a_light_original_down_to_it() {
        // A 720p HEVC film that holds 0.32 Mbit/s and peaks at 0.44, which a fixed ladder would
        // copy far heavier than itself
        let mut film = video_at("hevc", Some("Main"), 720, 320_000);
        for keyframe in &mut film.keyframes {
            keyframe.bytes = 230_000;
        }
        film.keyframes[5].bytes = 330_000;

        let qualities = qualities(&film);

        assert_eq!(
            names(&qualities),
            [QualityName::Original, IN_720P, IN_480P,]
        );
        // H.264 holds the same picture in about twice the bits, and 480p in its share of those
        assert_eq!(qualities[1].bit_rates.average, 640_000);
        assert_eq!(qualities[2].bit_rates.average, 284_666);
    }

    #[test]
    fn leaves_out_a_lower_quality_no_lighter_than_the_original() {
        // Its 480p would need 0.18 Mbit/s, the least that WatchClub encodes at, against the Original's
        // 0.15, which players read as the heavier stream of the two
        let qualities = qualities(&video_at("hevc", Some("Main"), 720, 150_000));

        assert_eq!(names(&qualities), [QualityName::Original, IN_720P]);
    }

    #[test]
    fn offers_no_quality_above_the_original() {
        let qualities = qualities(&video("hevc", Some("Main"), 480));

        // Its own Definition is already the lowest Quality, so it's the only one re-encoded
        assert_eq!(names(&qualities), [QualityName::Original, IN_480P,]);
        // In the Original's Definition, a Quality keeps its detail: twice the Original's 5 Mbit/s,
        // which its cap holds down
        assert_eq!(qualities[1].bit_rates.average, MAX_ENCODED_BIT_RATE);
    }

    #[test]
    fn encodes_no_quality_below_what_x264_holds_together() {
        // A 4K HEVC film of 0.4 Mbit/s: a share of its pixels would leave 720p at 89 kbit/s,
        // which x264 blocks apart, and 480p at 40
        let qualities = qualities(&video_at("hevc", Some("Main"), 2160, 400_000));

        assert_eq!(
            names(&qualities),
            [QualityName::Original, IN_1080P, IN_720P,]
        );
        // The floor holds the 720p up, and leaves 480p nothing lighter to offer
        assert_eq!(qualities[2].bit_rates.average, MIN_ENCODED_BIT_RATE);
    }

    #[test]
    fn states_what_the_original_needs_of_a_connection() {
        let mut film = video("h264", Some("High"), 1080);
        // A burst of twice the bit rate in the middle, which a player must download in time
        film.keyframes[5].bytes = BYTES_AT_FIVE_MEGABITS * 2;

        let qualities = qualities(&film);

        assert_eq!(qualities[0].bit_rates.peak, 10_000_000);
        assert_eq!(qualities[0].bit_rates.average, 5_500_000);
    }

    #[test]
    fn states_what_a_file_says_when_its_keyframes_hold_no_bytes() {
        let mut film = video("h264", Some("High"), 1080);
        for keyframe in &mut film.keyframes {
            keyframe.bytes = 0;
        }

        let qualities = qualities(&film);

        // Its Video Track states 4 Mbit/s
        assert_eq!(qualities[0].bit_rates.peak, 4_000_000);
        assert_eq!(qualities[0].bit_rates.average, 4_000_000);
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
    fn offers_a_tv_the_qualities_whose_codecs_it_names() {
        let av1 = video("av1", Some("Main"), 720);
        let hevc = video("hevc", Some("Main"), 720);
        // An H.264 one that no lower Quality goes below
        let small = video("h264", Some("High 4:2:2"), 480);

        assert_eq!(names(&qualities_for_chromecast(&av1)), [IN_720P, IN_480P]);
        assert_eq!(
            names(&qualities_for_chromecast(&hevc))[0],
            QualityName::Original
        );
        assert_eq!(
            names(&qualities_for_chromecast(&small)),
            [QualityName::Original]
        );
    }

    #[test]
    fn re_encodes_ten_bit_h264() {
        let mut film = video("h264", Some("High 10"), 720);
        film.video_track.track.bit_depth = Some(10);

        let qualities = qualities(&film);

        // No device decodes it, so it only plays re-encoded
        assert_eq!(names(&qualities), [IN_720P, IN_480P,]);
    }
}
