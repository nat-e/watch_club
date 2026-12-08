//! The Video and Audio Tracks of Media Files, as ffprobe reads them from a video, corrected with
//! what their titles say.
//!
//! Files often tag their tracks wrongly, or not at all: a French release can carry both VFF and VFQ
//! audio, told apart only by their titles. Reading a video corrects them once, and the Library
//! saves the corrected tracks, which the Player will read.

mod ffprobe;
mod languages;
mod titles;

use std::{path::Path, time::Duration};

use self::{ffprobe::Probe, titles::Title};

/// What a video holds: its format, duration and bit rate, and its tracks, corrected.
#[derive(Clone, Debug, PartialEq)]
pub struct VideoContents {
    /// ffprobe's name of its container, such as `matroska,webm`
    pub format: String,
    pub duration: Duration,
    /// In bits per second
    pub bit_rate: i64,
    pub video_tracks: Vec<VideoTrack>,
    pub audio_tracks: Vec<AudioTrack>,
}

/// A picture stream of a video, which cover art isn't.
#[derive(Clone, Debug, PartialEq)]
pub struct VideoTrack {
    /// Its place among the video's streams
    pub stream_index: i32,
    /// Such as `hevc`
    pub codec: String,
    /// Such as `Main 10`
    pub profile: Option<String>,
    pub level: Option<i32>,
    pub width: i32,
    pub height: i32,
    pub frame_rate: Option<f64>,
    /// In bits per second
    pub bit_rate: Option<i64>,
    pub bit_depth: Option<i32>,
    /// None for SDR
    pub hdr_format: Option<HdrFormat>,
    pub is_default: bool,
}

/// A sound stream of a video, such as the dialogue in one language, a commentary or an audio
/// description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioTrack {
    /// Its place among the video's streams
    pub stream_index: i32,
    /// Such as `eac3`
    pub codec: String,
    /// Its language as a canonical BCP 47 tag, with its region or script, such as `fr-CA`
    pub language: Option<String>,
    /// As the file names it
    pub title: Option<String>,
    pub channels: Option<i32>,
    pub is_default: bool,
    pub is_commentary: bool,
    pub is_audio_description: bool,
}

/// The HDR format of a Video Track, with what a Dolby Vision one shows on a screen without Dolby
/// Vision: HDR10, HLG, SDR, or nothing right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::Type)]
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

/// Reads the video with ffprobe, within 2 minutes, and returns what it holds, with its tracks
/// corrected.
///
/// It fails when ffprobe can't read the file, or when the file has no video stream or no
/// duration: no Player could play it.
pub(in crate::domain::library) async fn read_video(path: &Path) -> anyhow::Result<VideoContents> {
    let probe = ffprobe::probe(path).await?;
    video_contents(&probe)
}

/// Returns what ffprobe says the video holds, with its tracks corrected.
fn video_contents(probe: &Probe) -> anyhow::Result<VideoContents> {
    let Some(duration) = probe.format.duration() else {
        anyhow::bail!("ffprobe found no duration in the file");
    };
    let Some(bit_rate) = probe.format.bit_rate() else {
        anyhow::bail!("ffprobe found no bit rate in the file");
    };

    let video_tracks: Vec<VideoTrack> = probe
        .streams
        .iter()
        .filter(|stream| stream.is_video())
        .filter_map(video_track)
        .collect();
    if video_tracks.is_empty() {
        anyhow::bail!("the file has no video stream");
    }
    let audio_tracks = probe
        .streams
        .iter()
        .filter(|stream| stream.is_audio())
        .filter_map(audio_track)
        .collect();

    Ok(VideoContents {
        format: probe.format.name.clone(),
        duration,
        bit_rate,
        video_tracks,
        audio_tracks,
    })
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Returns what a video of 90 minutes holds, from what ffprobe says of its streams.
    fn contents(streams: serde_json::Value) -> anyhow::Result<VideoContents> {
        let mut probe = json!({
            "format": {"format_name": "matroska,webm", "duration": "5400.000000", "size": "4050000000"},
        });
        probe["streams"] = streams;
        video_contents(&serde_json::from_value(probe).unwrap())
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

    /// Returns the stream with the extra fields, which replace its own.
    fn with(mut stream: serde_json::Value, extra: serde_json::Value) -> serde_json::Value {
        if let (Some(fields), serde_json::Value::Object(extra)) = (stream.as_object_mut(), extra) {
            fields.extend(extra);
        }
        stream
    }

    #[test]
    fn reads_the_format_duration_and_bit_rate() {
        let contents = contents(json!([video(0, json!({}))])).unwrap();

        assert_eq!(contents.format, "matroska,webm");
        assert_eq!(contents.duration, Duration::from_mins(90));
        // From the size and duration, as the format gives no bit rate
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
    fn fails_a_file_without_video_or_duration() {
        let without_video = contents(json!([audio(0, json!({}))]));
        assert!(
            without_video
                .unwrap_err()
                .to_string()
                .contains("no video stream")
        );

        let probe: Probe = serde_json::from_value(json!({
            "format": {"format_name": "matroska,webm"},
            "streams": [video(0, json!({}))],
        }))
        .unwrap();
        assert!(
            video_contents(&probe)
                .unwrap_err()
                .to_string()
                .contains("no duration")
        );
    }
}
