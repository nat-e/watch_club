//! The Keyframes of a video: where the Player can cut it, and how many bytes of video each one
//! holds, up to the next.
//!
//! Every format WatchClub imports indexes its Keyframes: a Matroska file in its Cues, an MP4 in its
//! sample tables and an AVI in its index. Reading an index takes a few reads, where the frames say
//! the same at the cost of reading the whole file, so an import never reads one. A video whose
//! index is missing or can't be read, such as a Matroska file written as it was recorded or an MP4
//! in fragments, is skipped like a file ffprobe can't read, and the next import tries it again.

mod avi;
mod file;
mod matroska;
mod mp4;

use std::{path::Path, time::Duration};

use anyhow::Context;

use super::{Keyframe, VideoTrack, ffprobe::Probe};

/// Which of a file's video tracks to read the Keyframes of, as its index names it: its place among
/// them, and how many ffprobe found, which says whether the places can be trusted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct VideoTrackPlace {
    position: usize,
    count: usize,
}

/// The bit rates a file states, which say how much of a Matroska file's bytes is its video: its
/// Cues give places in the file, where every track's frames sit together.
///
/// `mkvmerge` and `MakeMKV` write each track's bit rate in the file, which ffprobe gives as the
/// track's bit rate or in a BPS tag. They're worth trusting only as a whole, which `matroska`
/// checks against the bytes the Cues count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct StatedBitRates {
    /// Where the file's times end: its start plus how long it plays, which the last Keyframe runs
    /// until
    tracks_end: Duration,
    /// Bits per second of every track that holds frames
    total: f64,
    /// Bits per second of the Default Video Track
    video: f64,
}

/// The formats WatchClub imports, each of which indexes its Keyframes its own way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Container {
    /// Matroska and `WebM`, which write the same index
    Matroska,
    /// MP4 and the other ISO base media files, such as MOV
    Mp4,
    Avi,
}

/// Returns the track's Keyframes, in order, from the file's index.
///
/// It fails when the file indexes none of them, such as a Matroska file without Cues, and when its
/// index can't be read: no Player could cut the video, so the import skips the file.
pub(super) async fn read(
    path: &Path,
    probe: &Probe,
    track: &VideoTrack,
) -> anyhow::Result<Vec<Keyframe>> {
    let format = &probe.format.name;
    let Some(container) = Container::of(format) else {
        anyhow::bail!("WatchClub reads no index of a {format} file");
    };
    let video_track = video_track_place(probe, track);

    let mut keyframes = match container {
        Container::Matroska => {
            matroska::read_keyframes(path, video_track, StatedBitRates::of(probe, track).as_ref())
                .await
        }
        Container::Mp4 => mp4::read_keyframes(path, video_track).await,
        Container::Avi => avi::read_keyframes(path, video_track).await,
    }
    .with_context(|| format!("failed to read the Keyframes a {format} file indexes"))?;

    in_time_order(&mut keyframes);
    anyhow::ensure!(!keyframes.is_empty(), "the file indexes no Keyframe");
    Ok(keyframes)
}

impl Container {
    /// Returns the container of a file, from the format names ffprobe gives it, such as
    /// `matroska,webm`, or None for a format WatchClub doesn't read.
    fn of(format: &str) -> Option<Self> {
        format.split(',').find_map(|name| match name {
            "matroska" | "webm" => Some(Self::Matroska),
            "mov" | "mp4" | "m4a" => Some(Self::Mp4),
            "avi" => Some(Self::Avi),
            _ => None,
        })
    }
}

impl VideoTrackPlace {
    /// Returns the file's video track at this place among them, or None when the file lists
    /// another number of them than ffprobe found: their places can't be matched then.
    fn among<T>(self, video_tracks: &[T]) -> Option<&T> {
        (video_tracks.len() == self.count).then(|| video_tracks.get(self.position))?
    }
}

impl StatedBitRates {
    /// Returns what the file states, or None when it leaves out how long it plays or the bit rate
    /// of a track that holds frames: nothing can be taken out of a Keyframe's bytes then.
    fn of(probe: &Probe, track: &VideoTrack) -> Option<Self> {
        let tracks_end = probe.format.start_time()? + probe.format.duration()?;

        let mut total = 0.0;
        for stream in probe.streams.iter().filter(|stream| stream.holds_frames()) {
            total += bits_per_second(stream.bit_rate()?);
        }
        let video = probe
            .streams
            .iter()
            .find(|stream| stream.index == track.stream_index)
            .and_then(super::ffprobe::Stream::bit_rate)?;

        Some(Self {
            tracks_end,
            total,
            video: bits_per_second(video),
        })
    }
}

/// Returns where the Video Track is among the file's video tracks, which an index names it by:
/// each format numbers its tracks its own way.
///
/// ffprobe gives a stream for each of a file's tracks, in the order the file lists them, so a video
/// track's place is its stream's place among the video streams. Every one of them counts, even
/// those too damaged to make a Video Track, and the attached pictures of a file's attachments count
/// for none: they come after its tracks.
fn video_track_place(probe: &Probe, track: &VideoTrack) -> VideoTrackPlace {
    let video_streams: Vec<i32> = probe
        .streams
        .iter()
        .filter(|stream| stream.is_video())
        .map(|stream| stream.index)
        .collect();
    let position = video_streams
        .iter()
        .position(|index| *index == track.stream_index)
        .expect("a Video Track comes from one of the file's video streams");

    VideoTrackPlace {
        position,
        count: video_streams.len(),
    }
}

/// Returns the bit rate as a number to count bytes with.
#[expect(clippy::cast_precision_loss, reason = "a bit rate is far below 2^53")]
fn bits_per_second(bit_rate: i64) -> f64 {
    bit_rate as f64
}

/// Leaves the Keyframes in order, each after the one before.
///
/// A file can list a Keyframe before the one it follows, such as when the frames of its video are
/// held in another order than they show. The Player cuts from one Keyframe to the next, so one
/// that goes back only adds its bytes to the Keyframe before it.
fn in_time_order(keyframes: &mut Vec<Keyframe>) {
    keyframes.dedup_by(|later, kept| {
        let goes_back = later.time <= kept.time;
        if goes_back {
            kept.bytes = kept.bytes.saturating_add(later.bytes);
        }
        goes_back
    });
}

/// Videos that ffmpeg makes, and what ffprobe reads of their frames, which the readers of the MP4
/// and AVI indexes are checked against: their indexes must say what the frames themselves do.
#[cfg(test)]
pub(super) mod test_videos {
    use std::{
        path::{Path, PathBuf},
        process::Command,
        time::Duration,
    };

    /// Writes a video of this many seconds with ffmpeg, with a Keyframe a second and an audio
    /// track, and returns its path.
    pub(super) fn write(folder: &Path, name: &str, seconds: u32, extra_args: &[&str]) -> PathBuf {
        let path = folder.join(name);
        let output = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(["-f", "lavfi", "-i"])
            .arg(format!("testsrc2=size=64x48:rate=10:duration={seconds}"))
            .args(["-f", "lavfi", "-i"])
            .arg(format!("sine=frequency=440:duration={seconds}"))
            .args(["-c:v", "libx264", "-g", "10", "-c:a", "aac"])
            .args(extra_args)
            .arg(&path)
            .output()
            .expect("ffmpeg runs, as mise installs it");
        assert!(
            output.status.success(),
            "ffmpeg failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        path
    }

    /// Returns when each Keyframe of the video's first video stream shows, and the bytes of all
    /// its frames, as ffprobe reads them from the packets of the whole file.
    pub(super) fn packets(path: &Path) -> (Vec<Duration>, u64) {
        let output = Command::new("ffprobe")
            .args(["-hide_banner", "-loglevel", "error"])
            .args(["-select_streams", "v:0"])
            .args(["-show_entries", "packet=pts_time,dts_time,size,flags"])
            .args(["-of", "csv=p=0"])
            .arg(path)
            .output()
            .expect("ffprobe runs, as mise installs it");
        assert!(output.status.success(), "ffprobe failed");

        let mut keyframe_times = Vec::new();
        let mut bytes = 0;
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            let fields: Vec<&str> = line.split(',').collect();
            let [shows_at, decodes_at, size, flags] = fields[..] else {
                continue;
            };
            bytes += size.parse::<u64>().unwrap();
            if flags.starts_with('K') {
                // An AVI writes only when each frame decodes, which is when it shows
                let seconds: f64 = shows_at.parse().or_else(|_| decodes_at.parse()).unwrap();
                keyframe_times.push(Duration::from_secs_f64(seconds));
            }
        }

        keyframe_times.sort_unstable();
        (keyframe_times, bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns a Keyframe at this second, holding these bytes.
    fn keyframe(seconds: f64, bytes: u64) -> Keyframe {
        Keyframe {
            time: Duration::from_secs_f64(seconds),
            bytes,
        }
    }

    #[test]
    fn keeps_the_keyframes_in_order() {
        let mut keyframes = vec![
            keyframe(0.0, 100),
            keyframe(6.0, 200),
            // Before the Keyframe it follows, which takes its bytes
            keyframe(5.0, 50),
            keyframe(12.0, 300),
        ];

        in_time_order(&mut keyframes);

        assert_eq!(
            keyframes,
            [keyframe(0.0, 100), keyframe(6.0, 250), keyframe(12.0, 300)]
        );
    }

    #[test]
    fn names_the_track_by_its_place_among_every_video_stream() {
        // A file whose first video stream is too damaged to make a Video Track, and whose second
        // one it marks default: the index still lists both tracks
        let probe: Probe = serde_json::from_value(serde_json::json!({
            "format": {"format_name": "matroska,webm"},
            "streams": [
                {"index": 0, "codec_type": "video", "codec_name": "hevc"},
                {"index": 1, "codec_type": "audio", "codec_name": "eac3"},
                {"index": 2, "codec_type": "video", "codec_name": "hevc", "width": 1920,
                 "height": 1080, "disposition": {"default": 1}},
            ],
        }))
        .unwrap();
        let video_tracks = super::super::video_tracks(&probe);
        let track = super::super::default_video_track(&video_tracks).unwrap();

        let place = video_track_place(&probe, track);

        assert_eq!(
            place,
            VideoTrackPlace {
                position: 1,
                count: 2
            }
        );
    }

    #[test]
    fn matches_a_track_to_the_one_at_its_place_in_the_file() {
        let place = VideoTrackPlace {
            position: 1,
            count: 2,
        };

        assert_eq!(place.among(&["first", "second"]), Some(&"second"));
        // The file lists video tracks ffprobe didn't give, so no place names one
        assert_eq!(place.among(&["first", "second", "third"]), None);
    }

    #[test]
    fn reads_the_index_of_the_formats_watchclub_imports() {
        assert_eq!(Container::of("matroska,webm"), Some(Container::Matroska));
        assert_eq!(Container::of("webm"), Some(Container::Matroska));
        assert_eq!(
            Container::of("mov,mp4,m4a,3gp,3g2,mj2"),
            Some(Container::Mp4)
        );
        assert_eq!(Container::of("avi"), Some(Container::Avi));
        assert_eq!(Container::of("mpegts"), None);
    }

    #[test]
    fn states_the_bit_rates_only_when_every_track_that_holds_frames_has_one() {
        let probe: Probe = serde_json::from_value(serde_json::json!({
            "format": {"format_name": "matroska,webm", "start_time": "0.000000",
                       "duration": "60.000000"},
            "streams": [
                {"index": 0, "codec_type": "video", "codec_name": "hevc", "width": 1920,
                 "height": 1080, "tags": {"BPS-eng": "4000000"}},
                {"index": 1, "codec_type": "audio", "codec_name": "eac3",
                 "tags": {"BPS": "640000"}},
                // An attachment, such as a font, holds no frames
                {"index": 2, "codec_type": "attachment", "codec_name": "ttf"},
            ],
        }))
        .unwrap();
        let video_tracks = super::super::video_tracks(&probe);
        let track = super::super::default_video_track(&video_tracks).unwrap();

        let rates = StatedBitRates::of(&probe, track).unwrap();

        assert_eq!(rates.tracks_end, Duration::from_secs(60));
        assert_eq!(rates.total, 4_640_000.0);
        assert_eq!(rates.video, 4_000_000.0);
    }

    #[test]
    fn states_no_bit_rates_when_a_track_leaves_its_own_out() {
        let probe: Probe = serde_json::from_value(serde_json::json!({
            "format": {"format_name": "matroska,webm", "start_time": "0.000000",
                       "duration": "60.000000"},
            "streams": [
                {"index": 0, "codec_type": "video", "codec_name": "hevc", "width": 1920,
                 "height": 1080, "tags": {"BPS-eng": "4000000"}},
                {"index": 1, "codec_type": "audio", "codec_name": "eac3"},
            ],
        }))
        .unwrap();
        let video_tracks = super::super::video_tracks(&probe);
        let track = super::super::default_video_track(&video_tracks).unwrap();

        assert_eq!(StatedBitRates::of(&probe, track), None);
    }
}
