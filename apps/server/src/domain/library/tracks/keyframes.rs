//! The Keyframes of a video: where the Player can cut it, and how many bytes of video each one
//! holds, up to the next.
//!
//! Every format WatchClub imports indexes its Keyframes: a Matroska file in its Cues, an MP4 in its
//! sample tables and an AVI in its index. `read_index` reads it in a few reads. The rare video whose
//! index is missing or can't be read, such as a Matroska file written as it was recorded or an MP4
//! in fragments, only says the same through its frames: `read_whole` reads them all, which reads the
//! whole file.
//!
//! Each reader gives a Keyframe's time in its file's own times, the ones ffprobe reads, and
//! `checked` counts them from the file's first frame, which is where ffmpeg's `-ss` counts from: a file
//! whose times start late, such as one cut out of a recording, still plays from nothing.

mod avi;
mod ebml;
mod file;
mod matroska;
mod mp4;
mod packets;

use std::{path::Path, time::Duration};

use anyhow::Context;

use super::{Keyframe, PlayableVideo, VideoTrack, ffprobe::Probe};

/// Which of a file's video tracks to read the Keyframes of, as its index names it: its place among
/// them, and how many ffprobe found, which says whether the places can be trusted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct VideoTrackPlace {
    position: usize,
    count: usize,
}

/// When a video's Keyframes show, and how long it lasts.
#[derive(Debug)]
pub(super) struct Timeline {
    pub duration: Duration,
    /// Those of its Default Video Track, in order
    pub keyframes: Vec<Keyframe>,
}

/// One frame of a video track, as its file's index or ffprobe lists it: whether it's a Keyframe,
/// when it shows, and how many bytes it takes.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Frame {
    pub is_keyframe: bool,
    pub time: Duration,
    pub bytes: u64,
}

/// The formats WatchClub imports, each of which indexes its Keyframes its own way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Container {
    /// Matroska and `WebM`, which write the same index
    Matroska,
    /// MP4 and the other ISO base media files, such as MOV
    Mp4,
    Avi,
}

/// Returns what the file says of the video's Keyframes, in its index, and of how long it lasts.
///
/// It fails when the file states no duration, when it indexes no Keyframe, such as a Matroska file
/// without Cues, and when its index can't be read.
pub(super) async fn read_index(
    full_path: &Path,
    video: &PlayableVideo,
) -> anyhow::Result<Timeline> {
    let duration = video
        .probe
        .format
        .duration()
        .context("ffprobe found no duration in the file")?;

    let container = video.container;
    let track = video.default_video_track();
    let video_track = VideoTrackPlace::of(&video.probe, track);
    // Only a Matroska file's Keyframes need what it states of its bit rates: its Cues count every
    // track's bytes together, where an MP4 and an AVI count the video's own
    let bit_rates = match container {
        Container::Matroska => matroska::StatedBitRates::of(&video.probe, track),
        Container::Mp4 | Container::Avi => None,
    };

    // Reading an index seeks through the file and walks its tables, which both belong off the
    // runtime
    let file = full_path.to_owned();
    let keyframes = tokio::task::spawn_blocking(move || match container {
        Container::Matroska => matroska::read_keyframes(&file, video_track, bit_rates),
        Container::Mp4 => mp4::read_keyframes(&file, video_track),
        Container::Avi => avi::read_keyframes(&file, video_track),
    })
    .await
    .context("the file's index was left unread")?
    .context("failed to read the Keyframes the file indexes")?;

    Ok(Timeline {
        duration,
        keyframes: checked(keyframes, video)?,
    })
}

/// Reads every frame of the video's Default Video Track, and returns when its Keyframes show and how
/// long it lasts: until its last frame ends.
///
/// It fails when ffprobe can't read the file, within 30 minutes, and when the frames make no video.
/// Dropping the future stops ffprobe.
pub(super) async fn read_whole(
    full_path: &Path,
    video: &PlayableVideo,
) -> anyhow::Result<Timeline> {
    let stream_index = video.default_video_track().stream_index;
    let packets = packets::read_packets(full_path, stream_index).await?;

    let ends_at = packets.iter().map(|packet| packet.ends_at).max();
    let duration = ends_at
        .unwrap_or_default()
        .saturating_sub(video.starts_at());
    anyhow::ensure!(!duration.is_zero(), "the frames of the file last no time");

    let keyframes = keyframes_of(packets.into_iter().map(|packet| packet.frame));
    Ok(Timeline {
        duration,
        keyframes: checked(keyframes, video)?,
    })
}

/// Returns the Keyframes counted from the file's start and in order, or fails when there are none or
/// they don't fit in the file. Both reads end with it.
fn checked(keyframes: Vec<Keyframe>, video: &PlayableVideo) -> anyhow::Result<Vec<Keyframe>> {
    let mut keyframes = from_the_files_start(keyframes, video.starts_at());
    in_time_order(&mut keyframes);

    anyhow::ensure!(!keyframes.is_empty(), "the file holds no Keyframe");
    anyhow::ensure!(
        fit_in_the_file(&keyframes, video.file_bytes),
        "a Keyframe holds more bytes than the file"
    );
    Ok(keyframes)
}

/// Returns the Keyframes the frames make: each one shows at its own time, and holds the bytes of
/// the frames up to the next one.
///
/// The frames are put in the order they show, which a file can hold them out of, and each one
/// counts toward the Keyframe shown at or before it. Those before the first Keyframe belong to
/// none: the Player can't cut there, so their bytes count for nothing.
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
    /// Returns the container a file's extension names, such as `mkv`, or None for a video
    /// WatchClub doesn't import.
    ///
    /// An import brings in one extension per container: the formats releases come in, which index
    /// their Keyframes.
    pub(super) fn of_extension(extension: &str) -> Option<Self> {
        match extension {
            "mkv" => Some(Self::Matroska),
            "mp4" => Some(Self::Mp4),
            "avi" => Some(Self::Avi),
            _ => None,
        }
    }

    /// Returns the container of a file, from the format names ffprobe gives it, such as
    /// `matroska,webm`, or None for a format WatchClub doesn't read.
    ///
    /// ffprobe names every format of a container's family, of which an import brings in the one
    /// extension `of_extension` takes: a file named `.mkv` holding `WebM` is read all the same.
    pub(super) fn of(format: &str) -> Option<Self> {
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

/// Returns the Keyframes counted from the file's first frame, where ffmpeg's `-ss` counts from,
/// rather than from the times the file itself holds.
fn from_the_files_start(keyframes: Vec<Keyframe>, file_starts_at: Duration) -> Vec<Keyframe> {
    keyframes
        .into_iter()
        .map(|keyframe| Keyframe {
            time: keyframe.time.saturating_sub(file_starts_at),
            bytes: keyframe.bytes,
        })
        .collect()
}

/// Returns whether the Keyframes fit in the file they come from: none of them holds more bytes
/// than it does.
///
/// Only a damaged index gives a Keyframe more bytes, by placing the next one further on than the
/// file ends.
fn fit_in_the_file(keyframes: &[Keyframe], file_bytes: u64) -> bool {
    keyframes
        .iter()
        .all(|keyframe| keyframe.bytes <= file_bytes)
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
        copy(video, path, seconds, &[]);
    }

    /// Copies it the same way, keeping the times it was written with, as `-copyts` does: the copy
    /// holds the times of the stretch it was cut from, which start late.
    pub(super) fn copy_from_keeping_the_times(video: &Path, path: &Path, seconds: &str) {
        copy(video, path, seconds, &["-copyts"]);
    }

    /// Copies the video from this second of it, without re-encoding, with these arguments before
    /// the cut.
    fn copy(video: &Path, path: &Path, seconds: &str, extra_args: &[&str]) {
        let output = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(extra_args)
            .args(["-ss", seconds, "-i"])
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
    use std::fs;

    use tempfile::TempDir;

    use super::{super::ffprobe, test_videos, *};

    /// How far apart the times of the index and of the frames may be: ffprobe writes microseconds
    const TIME_PRECISION: Duration = Duration::from_micros(2);

    /// Returns what the file holds, from ffprobe.
    async fn probe(path: &Path) -> PlayableVideo {
        PlayableVideo::of(ffprobe::probe(path).await.unwrap()).unwrap()
    }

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
    fn holds_no_keyframe_of_more_bytes_than_its_file() {
        let file_bytes = 1_000_000;

        assert!(fit_in_the_file(&[keyframe(0.0, 500_000)], file_bytes));
        // A damaged index, whose Keyframes are placed further apart than the file is long
        assert!(!fit_in_the_file(
            &[keyframe(0.0, 500_000), keyframe(1.0, u64::MAX)],
            file_bytes
        ));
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
        let video = probe(&path).await;

        let keyframes = read_index(&path, &video).await.unwrap().keyframes;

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

    #[tokio::test]
    async fn counts_the_keyframes_of_an_mp4_whose_edit_list_trims_its_start_from_its_first_frame() {
        let folder = TempDir::new().unwrap();
        // A file cut between two frames: its edit list cuts out the frames before the cut, which
        // the file still holds, and its times start at the first one it keeps
        let whole = test_videos::write(folder.path(), "whole.mp4", 4, &[]);
        let path = folder.path().join("trimmed.mp4");
        test_videos::copy_from(&whole, &path, "1.35");
        let video = probe(&path).await;

        let keyframes = read_index(&path, &video).await.unwrap().keyframes;

        let (keyframe_times, _) = test_videos::packets(&path);
        let times: Vec<Duration> = keyframes.iter().map(|keyframe| keyframe.time).collect();
        assert_eq!(times, keyframe_times);
        // The frames the edit list cut out show at the start, where the Player plays from
        assert_eq!(keyframes[0].time, Duration::ZERO);
    }

    #[tokio::test]
    async fn reads_in_the_frames_what_the_index_says_of_the_same_video() {
        let folder = TempDir::new().unwrap();
        let starts_late = ["-output_ts_offset", "60"];
        for (name, extra_args) in [
            ("video.mp4", &[][..]),
            ("video.mkv", &[]),
            ("video.avi", &[]),
            ("late.mkv", &starts_late),
        ] {
            let path = test_videos::write(folder.path(), name, 4, extra_args);
            let video = probe(&path).await;

            let timeline = read_whole(&path, &video).await.unwrap();

            let from_the_index = read_index(&path, &video).await.unwrap().keyframes;
            assert_eq!(timeline.keyframes.len(), from_the_index.len(), "{name}");
            for (keyframe, indexed) in timeline.keyframes.iter().zip(&from_the_index) {
                let difference = keyframe.time.abs_diff(indexed.time);
                assert!(difference <= TIME_PRECISION, "{name}: {difference:?}");
            }
            // It counts the video's own bytes, where an MKV's index counts every track's
            let (_, video_bytes) = test_videos::packets(&path);
            let bytes: u64 = timeline
                .keyframes
                .iter()
                .map(|keyframe| keyframe.bytes)
                .sum();
            assert_eq!(bytes, video_bytes, "{name}");
            assert_eq!(timeline.duration.as_secs_f64().round(), 4.0, "{name}");
        }
    }

    #[tokio::test]
    async fn fails_for_a_file_without_a_frame() {
        let folder = TempDir::new().unwrap();
        let path = test_videos::write_to_a_pipe(folder.path(), "recorded.mkv", 2);
        let video = probe(&path).await;
        // Its first Cluster, and everything after, never got written
        let mut bytes = fs::read(&path).unwrap();
        let cluster = bytes
            .windows(4)
            .position(|id| id == [0x1F, 0x43, 0xB6, 0x75])
            .unwrap();
        bytes.truncate(cluster);
        fs::write(&path, bytes).unwrap();

        assert!(read_whole(&path, &video).await.is_err());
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
    fn names_the_container_of_the_extensions_watchclub_imports() {
        assert_eq!(Container::of_extension("mkv"), Some(Container::Matroska));
        assert_eq!(Container::of_extension("mp4"), Some(Container::Mp4));
        assert_eq!(Container::of_extension("avi"), Some(Container::Avi));
        // Formats of the same families, which an import leaves out
        assert_eq!(Container::of_extension("webm"), None);
        assert_eq!(Container::of_extension("mov"), None);
        assert_eq!(Container::of_extension("ts"), None);
    }
}
