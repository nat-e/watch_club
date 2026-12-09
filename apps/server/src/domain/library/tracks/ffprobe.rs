//! ffprobe, which reads what a video or a subtitle file holds: its format and streams, in JSON whose
//! numbers come as text, and whose details hide in tags and side data, which this module reads.

use std::{collections::HashMap, path::Path, process::Stdio, time::Duration};

use anyhow::Context;
use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};

use super::HdrFormat;

/// The time ffprobe has to read a file, so that one file on a stuck disk can't hold an import
const TIMEOUT: Duration = Duration::from_mins(2);

/// The time ffprobe has to list a file's packets, which reads the whole file: long enough for a
/// large video on a slow disk, and short enough to leave an import's hour to the files after it
const PACKETS_TIMEOUT: Duration = Duration::from_mins(30);

/// What ffprobe says of a file.
#[derive(Debug, Deserialize)]
pub(super) struct Probe {
    pub format: Format,
    #[serde(default)]
    pub streams: Vec<Stream>,
}

/// What ffprobe says of a file's container.
#[derive(Debug, Deserialize)]
pub(super) struct Format {
    /// Such as `matroska,webm`
    #[serde(rename = "format_name")]
    pub name: String,
    duration: Option<String>,
    bit_rate: Option<String>,
    size: Option<String>,
}

/// What ffprobe says of one of a file's streams, of any kind.
#[derive(Debug, Deserialize)]
pub(super) struct Stream {
    pub index: i32,
    codec_type: Option<String>,
    codec_name: Option<String>,
    pub profile: Option<String>,
    level: Option<i32>,
    width: Option<i32>,
    height: Option<i32>,
    avg_frame_rate: Option<String>,
    r_frame_rate: Option<String>,
    bit_rate: Option<String>,
    bits_per_raw_sample: Option<String>,
    pix_fmt: Option<String>,
    color_transfer: Option<String>,
    channels: Option<i32>,
    /// The packets ffprobe counted, when asked to
    nb_read_packets: Option<String>,
    #[serde(default)]
    disposition: HashMap<String, i32>,
    #[serde(default)]
    tags: HashMap<String, String>,
    #[serde(default)]
    side_data_list: Vec<SideData>,
}

/// What ffprobe says of one of a stream's packets: a piece of it that the Player decodes at once.
pub(super) struct Packet {
    /// When it shows, or None when ffprobe says neither when it shows nor when it decodes
    pub time: Option<Duration>,
    /// Its bytes
    pub size: u64,
    /// Where it starts in the file, or None when the format doesn't say
    pub position: Option<u64>,
    /// Whether the Player can start playing at it: a Keyframe's packet
    pub is_keyframe: bool,
}

/// A piece of a stream's side data, of which only Dolby Vision's record matters here.
#[derive(Debug, Deserialize)]
struct SideData {
    side_data_type: Option<String>,
    dv_bl_signal_compatibility_id: Option<i32>,
}

/// Runs ffprobe on the file, and returns what it says of its format and streams.
pub(super) async fn probe(path: &Path) -> anyhow::Result<Probe> {
    run(path, &[]).await
}

/// Runs ffprobe on the subtitle file, and returns what it says of its format and streams, with the
/// packets of each stream counted: its lines.
///
/// Counting reads the whole file, which only a subtitle file is small enough for.
pub(super) async fn probe_subtitle_file(path: &Path) -> anyhow::Result<Probe> {
    run(path, &["-count_packets"]).await
}

/// Runs ffprobe on the file's stream, and hands it each of its packets, in the order the file
/// holds them, within 30 minutes.
///
/// Listing the packets reads the whole file, which takes minutes on a large one: only a format
/// without an index of its Keyframes is worth reading this way.
pub(super) async fn read_packets(
    path: &Path,
    stream_index: i32,
    mut read_packet: impl FnMut(Packet),
) -> anyhow::Result<()> {
    let mut ffprobe = tokio::process::Command::new("ffprobe")
        .args(["-hide_banner", "-loglevel", "error"])
        .args(["-select_streams", &stream_index.to_string()])
        .args(["-show_entries", "packet=pts_time,dts_time,size,pos,flags"])
        .args(["-of", "compact=p=0"])
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // A stuck ffprobe goes with the import that waits for it
        .kill_on_drop(true)
        .spawn()
        .context("failed to run ffprobe")?;
    let packets = ffprobe
        .stdout
        .take()
        .expect("ffprobe was spawned with a pipe for its output");
    let errors = ffprobe
        .stderr
        .take()
        .expect("ffprobe was spawned with a pipe for its errors");

    // Both pipes are read at once: ffprobe stops writing its packets once the other fills up
    let read_packets = async {
        let mut packets = BufReader::new(packets);
        // One line holds one packet, and a whole file holds millions of them: they share a buffer
        let mut line = String::new();
        loop {
            line.clear();
            if packets.read_line(&mut line).await? == 0 {
                break;
            }
            if let Some(packet) = packet(&line) {
                read_packet(packet);
            }
        }
        anyhow::Ok(())
    };
    let read_errors = async {
        let mut message = String::new();
        BufReader::new(errors).read_to_string(&mut message).await?;
        anyhow::Ok(message)
    };
    let read_output = async {
        let ((), message) = tokio::try_join!(read_packets, read_errors)
            .context("failed to read what ffprobe says of the file's packets")?;
        let status = ffprobe
            .wait()
            .await
            .context("failed to wait for ffprobe to read the file's packets")?;
        anyhow::ensure!(
            status.success(),
            "ffprobe couldn't read the file's packets: {}",
            message.trim()
        );
        anyhow::Ok(())
    };

    tokio::time::timeout(PACKETS_TIMEOUT, read_output)
        .await
        .map_err(|_| anyhow::anyhow!("ffprobe didn't read the file's packets within 30 minutes"))?
}

/// Returns the packet a line of ffprobe's output describes, such as
/// `pts_time=1.500000|dts_time=1.500000|size=4096|pos=28322|flags=K__`, or None for a line without
/// a size, which says nothing of the stream's bytes.
fn packet(line: &str) -> Option<Packet> {
    let mut shows_at = None;
    let mut decodes_at = None;
    let mut size = None;
    let mut position = None;
    let mut is_keyframe = false;
    for field in line.trim().split('|') {
        let Some((name, value)) = field.split_once('=') else {
            continue;
        };
        match name {
            "pts_time" => shows_at = seconds(value),
            "dts_time" => decodes_at = seconds(value),
            "size" => size = value.trim().parse().ok(),
            // -1 where the format doesn't say
            "pos" => position = value.trim().parse::<u64>().ok(),
            // Such as `K__`, where K says the Player can start playing at it
            "flags" => is_keyframe = value.starts_with('K'),
            _ => {}
        }
    }

    Some(Packet {
        time: shows_at.or(decodes_at),
        size: size?,
        position,
        is_keyframe,
    })
}

/// Returns the time in seconds, such as `1.500000`, or None when ffprobe gives none, which it
/// writes `N/A`. A time before the start of the file counts as its start.
fn seconds(value: &str) -> Option<Duration> {
    let seconds: f64 = value.trim().parse().ok()?;
    Duration::try_from_secs_f64(seconds.max(0.0)).ok()
}

/// Runs ffprobe on the file, with the extra arguments, and returns what it says of its format and
/// streams.
///
/// ffprobe reads up to 1 GB, or 200 seconds, of the file to find the details of every stream, as
/// Jellyfin does: its defaults miss streams that start late.
async fn run(path: &Path, extra_args: &[&str]) -> anyhow::Result<Probe> {
    let output = tokio::process::Command::new("ffprobe")
        .args(["-hide_banner", "-loglevel", "error", "-probesize", "1G"])
        .args(["-analyzeduration", "200M", "-print_format", "json"])
        .args(["-show_format", "-show_streams"])
        .args(extra_args)
        .arg(path)
        .stdin(Stdio::null())
        // A stuck ffprobe goes with the import that waits for it
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(TIMEOUT, output)
        .await
        .map_err(|_| anyhow::anyhow!("ffprobe didn't read the file within 2 minutes"))?
        .context("failed to run ffprobe")?;

    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("ffprobe couldn't read the file: {}", error.trim());
    }
    serde_json::from_slice(&output.stdout).context("ffprobe answered JSON it doesn't document")
}

impl Format {
    /// Returns how long the file plays, or None when ffprobe can't tell.
    pub fn duration(&self) -> Option<Duration> {
        let seconds: f64 = self.duration.as_deref()?.parse().ok()?;
        (seconds > 0.0)
            .then(|| Duration::try_from_secs_f64(seconds).ok())
            .flatten()
    }

    /// Returns the file's bit rate, in bits per second, from ffprobe, else from its size and
    /// duration.
    pub fn bit_rate(&self) -> Option<i64> {
        positive(self.bit_rate.as_deref()).or_else(|| {
            let size = positive(self.size.as_deref())?;
            let seconds = self.duration()?.as_secs_f64();
            // Truncating a bit rate drops less than a bit per second
            #[expect(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
            let bit_rate = (size as f64 * 8.0 / seconds) as i64;
            (bit_rate > 0).then_some(bit_rate)
        })
    }
}

impl Stream {
    /// Returns whether it's a picture stream that plays, rather than cover art.
    pub fn is_video(&self) -> bool {
        self.codec_type.as_deref() == Some("video") && !self.flag("attached_pic")
    }

    /// Returns whether it's a sound stream.
    pub fn is_audio(&self) -> bool {
        self.codec_type.as_deref() == Some("audio")
    }

    /// Returns whether it's a subtitle stream, of text or pictures.
    pub fn is_subtitle(&self) -> bool {
        self.codec_type.as_deref() == Some("subtitle")
    }

    /// Returns its codec, such as `hevc`, or None when ffprobe doesn't know it.
    pub fn codec(&self) -> Option<&str> {
        self.codec_name.as_deref().filter(|codec| !codec.is_empty())
    }

    /// Returns its codec's level, or None when it has none, which ffprobe writes -99.
    pub fn level(&self) -> Option<i32> {
        self.level.filter(|level| *level >= 0)
    }

    /// Returns its picture's width and height.
    pub fn size(&self) -> Option<(i32, i32)> {
        let width = self.width.filter(|width| *width > 0)?;
        let height = self.height.filter(|height| *height > 0)?;
        Some((width, height))
    }

    /// Returns its frames per second, such as 23.976 for `24000/1001`.
    pub fn frame_rate(&self) -> Option<f64> {
        let rate = self.avg_frame_rate.as_deref().filter(|rate| *rate != "0/0");
        let (frames, seconds) = rate.or(self.r_frame_rate.as_deref())?.split_once('/')?;
        let frame_rate = frames.parse::<f64>().ok()? / seconds.parse::<f64>().ok()?;
        (frame_rate.is_finite() && frame_rate > 0.0).then_some(frame_rate)
    }

    /// Returns its bit rate, in bits per second, from ffprobe, else from the statistics that
    /// mkvmerge writes in the file.
    pub fn bit_rate(&self) -> Option<i64> {
        positive(self.bit_rate.as_deref()).or_else(|| positive(self.tag_starting_with("BPS")))
    }

    /// Returns the bits of each of its pixels' colors, such as 10.
    pub fn bit_depth(&self) -> Option<i32> {
        positive(self.bits_per_raw_sample.as_deref())
            .and_then(|depth| i32::try_from(depth).ok())
            .or_else(|| bit_depth_of(self.pix_fmt.as_deref()?))
    }

    /// Returns its HDR format: Dolby Vision's, with what it shows on a screen without it, else the
    /// one its transfer function says, or None for SDR.
    pub fn hdr_format(&self) -> Option<HdrFormat> {
        let dolby_vision = self
            .side_data_list
            .iter()
            .find(|data| data.side_data_type.as_deref() == Some("DOVI configuration record"));
        if let Some(dolby_vision) = dolby_vision {
            return Some(match dolby_vision.dv_bl_signal_compatibility_id {
                // 6 is HDR10 as Blu-ray discs master it
                Some(1 | 6) => HdrFormat::DolbyVisionHdr10,
                Some(4) => HdrFormat::DolbyVisionHlg,
                Some(2) => HdrFormat::DolbyVisionSdr,
                _ => HdrFormat::DolbyVision,
            });
        }

        match self.color_transfer.as_deref() {
            Some("smpte2084") => Some(HdrFormat::Hdr10),
            Some("arib-std-b67") => Some(HdrFormat::Hlg),
            _ => None,
        }
    }

    /// Returns its sound channels, such as 6 for 5.1.
    pub fn channels(&self) -> Option<i32> {
        self.channels.filter(|channels| *channels > 0)
    }

    /// Returns whether its file flags it as its kind's default.
    pub fn is_default(&self) -> bool {
        self.flag("default")
    }

    /// Returns whether its file flags it as a commentary.
    pub fn is_commentary(&self) -> bool {
        self.flag("comment")
    }

    /// Returns whether its file flags it as an audio description, for blind and partially sighted
    /// viewers.
    pub fn is_audio_description(&self) -> bool {
        self.flag("visual_impaired") || self.flag("descriptions")
    }

    /// Returns whether its file flags it as forced: subtitles that only translate what the audio's
    /// language doesn't cover.
    pub fn is_forced(&self) -> bool {
        self.flag("forced")
    }

    /// Returns whether its file flags it for deaf and hard of hearing viewers, as subtitles that
    /// also describe sounds, or as captions, which do too.
    pub fn is_sdh(&self) -> bool {
        self.flag("hearing_impaired") || self.flag("captions")
    }

    /// Returns its number of subtitle lines: the packets ffprobe counted, else the statistics that
    /// mkvmerge writes in the file, or None when neither is there.
    pub fn line_count(&self) -> Option<i64> {
        let count = self
            .nb_read_packets
            .as_deref()
            .or_else(|| self.tag_starting_with("NUMBER_OF_FRAMES"))?;
        count.trim().parse().ok().filter(|count| *count >= 0)
    }

    /// Returns the language its file tags it with, such as `fre` or `fr-CA`, as the file writes it.
    pub fn language(&self) -> Option<&str> {
        self.tag("language")
    }

    /// Returns the title its file gives it.
    pub fn title(&self) -> Option<&str> {
        self.tag("title")
    }

    /// Returns whether ffprobe sets this disposition flag.
    fn flag(&self, name: &str) -> bool {
        self.disposition.get(name).is_some_and(|value| *value != 0)
    }

    /// Returns the tag with this name, whatever its case, unless it's blank.
    fn tag(&self, name: &str) -> Option<&str> {
        self.tags
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.trim())
            .filter(|value| !value.is_empty())
    }

    /// Returns the first tag whose name starts with this, such as `BPS` or `BPS-eng`, which
    /// mkvmerge suffixes with the track's language.
    fn tag_starting_with(&self, prefix: &str) -> Option<&str> {
        self.tags
            .iter()
            .find(|(key, _)| key.starts_with(prefix))
            .map(|(_, value)| value.as_str())
    }
}

/// Returns the number, when it's above 0.
fn positive(text: Option<&str>) -> Option<i64> {
    text?.trim().parse().ok().filter(|number| *number > 0)
}

/// Returns the bits of each color of a pixel format, such as 10 for `yuv420p10le` or `p010le`, or 8
/// for `yuv420p`.
fn bit_depth_of(pixel_format: &str) -> Option<i32> {
    let name = pixel_format
        .strip_suffix("le")
        .or_else(|| pixel_format.strip_suffix("be"))
        .unwrap_or(pixel_format);
    let letters = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let digits = &name[letters.len()..];

    // The planar formats end with `p`, then their depth when it's above 8
    if !letters.ends_with('p') {
        return None;
    }
    if digits.is_empty() {
        return Some(8);
    }
    digits.parse().ok().filter(|depth| *depth > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_a_packet_holds() {
        let line = "pts_time=1.500000|dts_time=1.400000|size=4096|pos=28322|flags=K__";

        let packet = packet(line).unwrap();

        assert_eq!(packet.time, Some(Duration::from_millis(1500)));
        assert_eq!(packet.size, 4096);
        assert_eq!(packet.position, Some(28322));
        assert!(packet.is_keyframe);
    }

    #[test]
    fn reads_a_packet_whose_file_says_little_of_it() {
        let read = packet("pts_time=N/A|dts_time=-0.100000|size=512|pos=-1|flags=___").unwrap();

        // It decodes before the start of the file, where nothing shows
        assert_eq!(read.time, Some(Duration::ZERO));
        assert_eq!(read.position, None);
        assert!(!read.is_keyframe);
        // A line without a size says nothing of the file's bytes
        assert!(packet("pts_time=1.000000|flags=K__").is_none());
    }

    #[test]
    fn reads_the_bit_depth_of_a_pixel_format() {
        assert_eq!(bit_depth_of("yuv420p"), Some(8));
        assert_eq!(bit_depth_of("yuvj420p"), Some(8));
        assert_eq!(bit_depth_of("yuv420p10le"), Some(10));
        assert_eq!(bit_depth_of("yuv422p12be"), Some(12));
        assert_eq!(bit_depth_of("p010le"), Some(10));
        assert_eq!(bit_depth_of("rgb24"), None);
        assert_eq!(bit_depth_of("nv12"), None);
    }
}
