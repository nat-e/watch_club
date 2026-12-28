//! The frames of a video, as ffprobe lists them from its packets: what the video holds whatever its
//! file says of it. Listing them reads the whole file, so only a video without an index needs it.

use std::{path::Path, process::Stdio, time::Duration};

use anyhow::Context;
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::ChildStdout,
    time,
};

use super::Frame;
use crate::{
    domain::library::tracks::ffprobe::{READING_OPTIONS, seconds},
    utils::processes::{last_error_lines, lowest_priority_command},
};

/// How long ffprobe has to read the whole file. With the 25 minutes in which an import starts such
/// reads, it stays under the hour a job gets
const TIMEOUT: Duration = Duration::from_mins(30);

/// What ffprobe writes of each packet, in its own order: `parse_packet` reads them
const PACKET_FIELDS: &str = "packet=pts_time,dts_time,duration_time,size,flags";

/// A packet of a video's stream, which holds one of its frames.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Packet {
    pub frame: Frame,
    /// When its frame stops showing
    pub ends_at: Duration,
}

/// Reads the packets of the file's stream, in the order the file holds them.
///
/// It fails when ffprobe can't read the file, within 30 minutes. Dropping the future stops ffprobe.
pub(super) async fn read_packets(
    full_path: &Path,
    stream_index: i32,
) -> anyhow::Result<Vec<Packet>> {
    time::timeout(TIMEOUT, run_ffprobe(full_path, stream_index))
        .await
        .context("ffprobe didn't read the frames within 30 minutes")?
}

/// Runs ffprobe on the whole file, and returns the packets it lists of the stream.
async fn run_ffprobe(full_path: &Path, stream_index: i32) -> anyhow::Result<Vec<Packet>> {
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
    let output = ffprobe.stdout.take().expect("ffprobe's output is a pipe");
    let errors = ffprobe.stderr.take().expect("ffprobe's errors are a pipe");

    // Both at once, as ffprobe stops when one of its pipes is full
    let (packets, errors) = tokio::join!(parse_packets(output), last_error_lines(errors));
    let packets = packets.context("failed to read the frames ffprobe lists")?;

    let status = ffprobe.wait().await.context("failed to wait for ffprobe")?;
    anyhow::ensure!(status.success(), "ffprobe {status}: {errors}");
    Ok(packets)
}

/// Returns the packets that ffprobe writes, one a line.
async fn parse_packets(output: ChildStdout) -> std::io::Result<Vec<Packet>> {
    let mut packets = Vec::new();
    let mut lines = BufReader::new(output).lines();
    while let Some(line) = lines.next_line().await? {
        packets.extend(parse_packet(&line));
    }
    Ok(packets)
}

/// Returns the packet of a line, such as `1.200000,1.100000,0.100000,2048,K__`, or None for one
/// without any time or size.
///
/// An AVI writes only when each frame decodes, which is when it shows. A frame that doesn't say how
/// long it lasts ends when it shows.
fn parse_packet(line: &str) -> Option<Packet> {
    let mut fields = line.split(',');
    let shows_at = seconds(fields.next()?);
    let decodes_at = seconds(fields.next()?);
    let lasts = seconds(fields.next()?).unwrap_or_default();
    let bytes = fields.next()?.parse().ok()?;
    let is_keyframe = fields.next()?.starts_with('K');

    let time = shows_at.or(decodes_at)?;
    Some(Packet {
        frame: Frame {
            is_keyframe,
            time,
            bytes,
        },
        ends_at: time.saturating_add(lasts),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_packets_that_leave_something_out() {
        let packet = |is_keyframe, shows_at, ends_at| Packet {
            frame: Frame {
                is_keyframe,
                time: Duration::from_secs(shows_at),
                bytes: 100,
            },
            ends_at: Duration::from_secs(ends_at),
        };

        assert_eq!(
            parse_packet("2.000000,1.000000,3.000000,100,K__"),
            Some(packet(true, 2, 5))
        );
        assert_eq!(
            parse_packet("N/A,1.000000,N/A,100,___"),
            Some(packet(false, 1, 1))
        );
        assert_eq!(parse_packet("N/A,N/A,3.000000,100,K__"), None);
        assert_eq!(parse_packet("2.000000,1.000000,3.000000,N/A,K__"), None);
        assert_eq!(parse_packet(""), None);
    }
}
