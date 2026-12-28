//! The frames of a video, as ffprobe lists them from its packets: what the video holds whatever its
//! file says of it. Listing them reads the whole file, so only a video without an index needs it.

use std::{path::Path, process::Stdio, time::Duration};

use anyhow::Context;
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::ChildStdout,
    time,
};

use super::{Frame, PlayableVideo, Timeline, checked, keyframes_of};
use crate::{
    domain::library::tracks::ffprobe::{READING_OPTIONS, seconds},
    utils::processes::{last_error_lines, lowest_priority_command},
};

/// How long ffprobe has to read the whole file. With the 25 minutes in which an import starts such
/// reads, it stays under the hour a job gets
const TIMEOUT: Duration = Duration::from_mins(30);

/// What ffprobe writes of each packet, in its own order: `parse_packet` reads them
const PACKET_FIELDS: &str = "packet=pts_time,dts_time,duration_time,size,flags";

/// Reads every frame of the video's Default Video Track, and returns when its Keyframes show and how
/// long it lasts: until its last frame ends.
///
/// It fails when ffprobe can't read the file, within 30 minutes, and when the frames make no video.
/// Dropping the future stops ffprobe.
pub(in crate::domain::library::tracks) async fn read(
    full_path: &Path,
    video: &PlayableVideo,
) -> anyhow::Result<Timeline> {
    let stream_index = video.default_video_track().stream_index;
    let frames = time::timeout(TIMEOUT, list_frames(full_path, stream_index))
        .await
        .context("ffprobe didn't read the frames within 30 minutes")??;

    let ends_at = frames.iter().map(|(_, ends_at)| *ends_at).max();
    let duration = ends_at
        .unwrap_or_default()
        .saturating_sub(video.starts_at());
    anyhow::ensure!(!duration.is_zero(), "the frames of the file last no time");

    let keyframes = keyframes_of(frames.into_iter().map(|(frame, _)| frame));
    Ok(Timeline {
        duration,
        keyframes: checked(keyframes, video)?,
    })
}

/// Returns the frames of the stream, in the order the file holds them, each with when it ends.
async fn list_frames(
    full_path: &Path,
    stream_index: i32,
) -> anyhow::Result<Vec<(Frame, Duration)>> {
    let mut ffprobe = lowest_priority_command("ffprobe")
        .args(READING_OPTIONS)
        .args(["-select_streams", &stream_index.to_string()])
        .args(["-show_entries", PACKET_FIELDS, "-of", "csv=p=0"])
        .arg(full_path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .context("failed to start ffprobe")?;
    let packets = ffprobe.stdout.take().expect("ffprobe's output is a pipe");
    let errors = ffprobe.stderr.take().expect("ffprobe's errors are a pipe");

    // Both at once, as ffprobe stops when one of its pipes is full
    let (frames, errors) = tokio::join!(parse_packets(packets), last_error_lines(errors));
    let frames = frames.context("failed to read the frames ffprobe lists")?;

    let status = ffprobe.wait().await.context("failed to wait for ffprobe")?;
    anyhow::ensure!(status.success(), "ffprobe {status}: {errors}");
    Ok(frames)
}

/// Returns the frames of the packets that ffprobe writes, one a line.
async fn parse_packets(packets: ChildStdout) -> std::io::Result<Vec<(Frame, Duration)>> {
    let mut frames = Vec::new();
    let mut lines = BufReader::new(packets).lines();
    while let Some(line) = lines.next_line().await? {
        frames.extend(parse_packet(&line));
    }
    Ok(frames)
}

/// Returns the frame of a packet, such as `1.200000,1.100000,0.100000,2048,K__`, with when it ends,
/// or None for one without any time or size.
///
/// An AVI writes only when each frame decodes, which is when it shows. A frame that doesn't say how
/// long it lasts ends when it shows.
fn parse_packet(line: &str) -> Option<(Frame, Duration)> {
    let mut fields = line.split(',');
    let shows_at = seconds(fields.next()?);
    let decodes_at = seconds(fields.next()?);
    let lasts = seconds(fields.next()?).unwrap_or_default();
    let bytes = fields.next()?.parse().ok()?;
    let is_keyframe = fields.next()?.starts_with('K');

    let time = shows_at.or(decodes_at)?;
    let frame = Frame {
        is_keyframe,
        time,
        bytes,
    };
    Some((frame, time.saturating_add(lasts)))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::{
        super::{read_index, test_videos},
        *,
    };
    use crate::domain::library::tracks::ffprobe;

    /// How far apart the times of the index and of the frames may be: ffprobe writes microseconds
    const TIME_PRECISION: Duration = Duration::from_micros(2);

    /// Returns what the file holds, from ffprobe.
    async fn probe(path: &Path) -> PlayableVideo {
        PlayableVideo::of(ffprobe::probe(path).await.unwrap()).unwrap()
    }

    #[tokio::test]
    async fn reads_what_the_index_says_of_the_same_video() {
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

            let timeline = read(&path, &video).await.unwrap();

            let from_the_index = read_index(&path, &video).await.unwrap();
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

        assert!(read(&path, &video).await.is_err());
    }

    #[test]
    fn reads_the_packets_that_leave_something_out() {
        let parsed =
            |line| parse_packet(line).map(|(frame, ends_at)| (frame.time, frame.bytes, ends_at));
        let seconds = Duration::from_secs;

        assert_eq!(
            parsed("2.000000,1.000000,3.000000,100,K__"),
            Some((seconds(2), 100, seconds(5)))
        );
        assert_eq!(
            parsed("N/A,1.000000,N/A,100,___"),
            Some((seconds(1), 100, seconds(1)))
        );
        assert_eq!(parsed("N/A,N/A,3.000000,100,K__"), None);
        assert_eq!(parsed("2.000000,1.000000,3.000000,N/A,K__"), None);
        assert_eq!(parsed(""), None);
    }
}
