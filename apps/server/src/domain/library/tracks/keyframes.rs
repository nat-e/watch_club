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

/// One frame of a video track, as its file's index lists it: whether it's a Keyframe, when it
/// shows, and how many bytes it takes.
pub(super) struct Frame {
    pub is_keyframe: bool,
    pub time: Duration,
    pub bytes: u64,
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
    let video_track = VideoTrackPlace::of(probe, track);
    let bit_rates = StatedBitRates::of(probe, track);
    let file_starts_at = probe.format.start_time().unwrap_or_default();

    // Reading an index seeks through the file and walks its tables, which both belong off the
    // runtime
    let file = path.to_owned();
    let keyframes = tokio::task::spawn_blocking(move || match container {
        Container::Matroska => matroska::read_keyframes(&file, video_track, bit_rates),
        Container::Mp4 => mp4::read_keyframes(&file, video_track),
        Container::Avi => avi::read_keyframes(&file, video_track),
    })
    .await
    .context("the file's index was left unread")?
    .with_context(|| format!("failed to read the Keyframes a {format} file indexes"))?;

    let mut keyframes = from_the_files_start(keyframes, file_starts_at);
    in_time_order(&mut keyframes);
    anyhow::ensure!(!keyframes.is_empty(), "the file indexes no Keyframe");
    Ok(keyframes)
}

/// Returns the Keyframes the frames make: each one shows at its own time, and holds the bytes of
/// the frames up to the next one.
///
/// The frames come in the order the file holds them, which a video whose frames are held in
/// another order than they show isn't cut in, so each one counts toward the Keyframe shown at or
/// before it. Those before the first Keyframe belong to none: the Player can't cut there, so their
/// bytes count for nothing.
pub(super) fn keyframes_of(frames: impl IntoIterator<Item = Frame>) -> Vec<Keyframe> {
    let mut frames: Vec<Frame> = frames.into_iter().collect();
    frames.sort_by_key(|frame| frame.time);

    let mut keyframes: Vec<Keyframe> = Vec::new();
    for frame in frames {
        if frame.is_keyframe {
            keyframes.push(Keyframe {
                time: frame.time,
                bytes: 0,
            });
        }
        if let Some(keyframe) = keyframes.last_mut() {
            keyframe.bytes = keyframe.bytes.saturating_add(frame.bytes);
        }
    }
    keyframes
}

/// Returns the number as one to count times, bytes and bit rates with.
#[expect(
    clippy::cast_precision_loss,
    reason = "a file's times, bytes and bit rates are far below 2^53"
)]
pub(super) fn as_f64(number: impl Into<i128>) -> f64 {
    number.into() as f64
}

impl Container {
    /// Returns the container of a file, from the format names ffprobe gives it, such as
    /// `matroska,webm`, or None for a format WatchClub doesn't read.
    ///
    /// It reads the formats that `sources` brings in, and nothing else: the two lists change
    /// together.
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
    /// Returns where the Video Track is among the file's video tracks, which an index names it by:
    /// each format numbers its tracks its own way.
    ///
    /// ffprobe gives a stream for each of a file's tracks, in the order the file lists them, so a
    /// video track's place is its stream's place among the video streams. Every one of them
    /// counts, even those too damaged to make a Video Track, and the attached pictures of a file's
    /// attachments count for none: they come after its tracks.
    fn of(probe: &Probe, track: &VideoTrack) -> Self {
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

        Self {
            position,
            count: video_streams.len(),
        }
    }

    /// Returns the file's video track at this place among them.
    ///
    /// It fails when the file lists another number of them than ffprobe found: their places can't
    /// be matched then.
    fn among<T>(self, video_tracks: &[T]) -> anyhow::Result<&T> {
        video_tracks
            .get(self.position)
            .filter(|_| video_tracks.len() == self.count)
            .context("the file lists other video tracks than ffprobe found")
    }
}

impl StatedBitRates {
    /// Returns what the file states, or None when it leaves out how long it plays or the bit rate
    /// of a track that holds frames: nothing can be taken out of a Keyframe's bytes then.
    fn of(probe: &Probe, track: &VideoTrack) -> Option<Self> {
        let tracks_end = probe.format.start_time()? + probe.format.duration()?;

        let mut total = 0.0;
        for stream in probe.streams.iter().filter(|stream| stream.holds_frames()) {
            total += as_f64(stream.bit_rate()?);
        }
        let video = probe
            .streams
            .iter()
            .find(|stream| stream.index == track.stream_index)
            .and_then(super::ffprobe::Stream::bit_rate)?;

        Some(Self {
            tracks_end,
            total,
            video: as_f64(video),
        })
    }
}

/// Returns the Keyframes counted from the start of the file, as ffmpeg's `-ss` counts what it
/// seeks to: a file whose times start late, such as one cut out of a recording, still plays from
/// its first frame.
fn from_the_files_start(keyframes: Vec<Keyframe>, file_starts_at: Duration) -> Vec<Keyframe> {
    keyframes
        .into_iter()
        .map(|keyframe| Keyframe {
            time: keyframe.time.saturating_sub(file_starts_at),
            bytes: keyframe.bytes,
        })
        .collect()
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

/// Videos that ffmpeg makes, and what ffprobe reads of their frames, which the readers of the
/// indexes are checked against: an index must say what the frames themselves do.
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
        run_ffmpeg(
            seconds,
            extra_args,
            &["-y".to_owned(), path.display().to_string()],
        );
        path
    }

    /// Writes the same video to a pipe, as a recording is written, and returns its path: a file
    /// written that way says how long neither its Segment nor its Clusters are, and indexes
    /// nothing.
    pub(super) fn write_to_a_pipe(folder: &Path, name: &str, seconds: u32) -> PathBuf {
        let path = folder.join(name);
        let format = match path.extension().and_then(|extension| extension.to_str()) {
            Some("mkv") => "matroska",
            Some(extension) => extension,
            None => panic!("a test video is named after its format"),
        };

        let file = std::fs::File::create(&path).expect("the folder takes a file");
        let output = ffmpeg(seconds, &[])
            .args(["-f", format, "-"])
            .stdout(file)
            .output()
            .expect("ffmpeg runs, as mise installs it");
        assert!(
            output.status.success(),
            "ffmpeg failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        path
    }

    /// Writes a picture with ffmpeg, such as the cover art a file attaches, and returns its path.
    pub(super) fn write_picture(folder: &Path, name: &str) -> PathBuf {
        let path = folder.join(name);
        let output = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args([
                "-f",
                "lavfi",
                "-i",
                "color=c=red:size=64x48",
                "-frames:v",
                "1",
            ])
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

    /// Copies the video from this second of it, without re-encoding, as a release cut out of a
    /// recording is: the file then starts between two frames, which its edit list says.
    pub(super) fn copy_from(video: &Path, path: &Path, seconds: &str) {
        let output = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-ss",
                seconds,
                "-i",
            ])
            .arg(video)
            .args(["-c", "copy"])
            .arg(path)
            .output()
            .expect("ffmpeg runs, as mise installs it");
        assert!(
            output.status.success(),
            "ffmpeg failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    /// Returns when each Keyframe of the video's first video stream shows, in the file's own
    /// times, and the bytes of all its frames, as ffprobe reads them from the packets of the whole
    /// file.
    ///
    /// A frame that shows before the file's times start, as the frames an edit list cuts out do,
    /// counts at its start, as a Keyframe WatchClub saves does.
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
                keyframe_times.push(Duration::try_from_secs_f64(seconds.max(0.0)).unwrap());
            }
        }

        keyframe_times.sort_unstable();
        (keyframe_times, bytes)
    }

    /// Returns when the file's times start, in seconds, which ffmpeg's `-ss` counts from.
    pub(super) fn start_time(path: &Path) -> f64 {
        let output = Command::new("ffprobe")
            .args(["-hide_banner", "-loglevel", "error"])
            .args(["-show_entries", "format=start_time", "-of", "csv=p=0"])
            .arg(path)
            .output()
            .expect("ffprobe runs, as mise installs it");
        assert!(output.status.success(), "ffprobe failed");

        String::from_utf8_lossy(&output.stdout)
            .trim()
            .parse()
            .unwrap_or(0.0)
    }

    /// Runs ffmpeg on a video of this many seconds, and fails loudly when it does.
    fn run_ffmpeg(seconds: u32, extra_args: &[&str], output_args: &[String]) {
        let output = ffmpeg(seconds, extra_args)
            .args(output_args)
            .output()
            .expect("ffmpeg runs, as mise installs it");
        assert!(
            output.status.success(),
            "ffmpeg failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    /// The ffmpeg command that writes a video of this many seconds, with a Keyframe a second and
    /// an audio track, waiting for its output to be named.
    fn ffmpeg(seconds: u32, extra_args: &[&str]) -> Command {
        let mut command = Command::new("ffmpeg");
        command
            .args(["-hide_banner", "-loglevel", "error"])
            .args(["-f", "lavfi", "-i"])
            .arg(format!("testsrc2=size=64x48:rate=10:duration={seconds}"))
            .args(["-f", "lavfi", "-i"])
            .arg(format!("sine=frequency=440:duration={seconds}"))
            .args(["-c:v", "libx264", "-g", "10", "-c:a", "aac"])
            .args(extra_args);
        command
    }
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::{test_videos, *};

    /// Returns a Keyframe at this second, holding these bytes.
    fn keyframe(seconds: f64, bytes: u64) -> Keyframe {
        Keyframe {
            time: Duration::from_secs_f64(seconds),
            bytes,
        }
    }

    /// A frame of a video, which shows at this second and takes these bytes.
    fn frame(is_keyframe: bool, seconds: f64, bytes: u64) -> Frame {
        Frame {
            is_keyframe,
            time: Duration::from_secs_f64(seconds),
            bytes,
        }
    }

    #[test]
    fn gives_each_keyframe_the_bytes_of_the_frames_it_starts() {
        let frames = [
            // Before the first Keyframe: no Keyframe holds them
            frame(false, 0.0, 10),
            frame(true, 1.0, 100),
            frame(false, 2.0, 20),
            frame(true, 3.0, 200),
        ];

        let keyframes = keyframes_of(frames);

        assert_eq!(keyframes, [keyframe(1.0, 120), keyframe(3.0, 200)]);
    }

    #[test]
    fn counts_a_frame_held_out_of_order_toward_the_keyframe_it_shows_after() {
        // A video with B-frames holds a frame before the Keyframe it shows after
        let frames = [
            frame(true, 0.0, 100),
            frame(false, 2.0, 20),
            frame(true, 1.0, 200),
        ];

        let keyframes = keyframes_of(frames);

        assert_eq!(keyframes, [keyframe(0.0, 100), keyframe(1.0, 220)]);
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

    #[tokio::test]
    async fn counts_the_keyframes_of_a_file_whose_times_start_late_from_its_start() {
        let folder = TempDir::new().unwrap();
        // A file whose times start at a minute, as one cut out of a recording does
        let path = test_videos::write(
            folder.path(),
            "late.mp4",
            4,
            &[
                "-output_ts_offset",
                "60",
                "-muxpreload",
                "0",
                "-muxdelay",
                "0",
            ],
        );
        let probe = super::super::ffprobe::probe(&path).await.unwrap();
        let video_tracks = super::super::video_tracks(&probe);
        let track = super::super::default_video_track(&video_tracks).unwrap();

        let keyframes = read(&path, &probe, track).await.unwrap();

        // The file's own times start a minute in, where its Keyframes start at nothing
        let starts_at = Duration::from_secs_f64(test_videos::start_time(&path));
        assert!(starts_at > Duration::from_secs(59));
        let (keyframe_times, _) = test_videos::packets(&path);
        let from_the_start: Vec<Duration> = keyframe_times
            .iter()
            .map(|time| time.saturating_sub(starts_at))
            .collect();
        let times: Vec<Duration> = keyframes.iter().map(|keyframe| keyframe.time).collect();
        assert_eq!(times, from_the_start);
        // The first Keyframe starts the file, rather than a minute into its times
        assert!(keyframes[0].time < Duration::from_secs(1));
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

        let place = VideoTrackPlace::of(&probe, track);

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

        assert_eq!(place.among(&["first", "second"]).unwrap(), &"second");
        // The file lists video tracks ffprobe didn't give, so no place names one
        assert!(place.among(&["first", "second", "third"]).is_err());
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
