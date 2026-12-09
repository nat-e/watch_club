//! The Keyframes of a video: where the Player can cut it, and how many bytes each cut holds.
//!
//! A Matroska file indexes its Keyframes, which reading its index gives in a moment. Any other
//! file says where they are in its packets, which ffprobe only lists by reading the whole file.
//! The Player needs them all before it streams a Media File, so an import reads them once.

mod matroska;

use std::{path::Path, time::Duration};

use anyhow::Context;
use tracing::Level;

use super::{Keyframe, ffprobe};

/// Where the Video Track whose Keyframes to read is, as each way of reading them names it: the
/// Default Video Track, the only one the Player plays.
#[derive(Clone, Copy, Debug)]
pub(super) struct TrackToRead {
    /// Its place among the file's streams, which ffprobe picks it by
    pub stream_index: i32,
    /// Its place among the file's video tracks, which the Matroska index names it by: Matroska
    /// numbers its tracks its own way
    pub video_track_position: usize,
}

/// Returns the track's Keyframes, in order: those the file's Matroska index lists, else those its
/// packets say, which reads the whole file.
///
/// It fails when the file has no Keyframe, as no Player could cut it, and when reading its
/// packets fails.
pub(super) async fn read(
    path: &Path,
    format: &str,
    track: TrackToRead,
) -> anyhow::Result<Vec<Keyframe>> {
    let keyframes = match from_the_matroska_index(path, format, track).await {
        Some(keyframes) => keyframes,
        None => from_the_packets(path, track.stream_index).await?,
    };

    let keyframes = in_time_order(keyframes);
    anyhow::ensure!(!keyframes.is_empty(), "the video has no Keyframe");
    Ok(keyframes)
}

/// Returns the Keyframes the file's Matroska index lists, or None when the file isn't a Matroska
/// one, has no index of the track, or has an index that can't be read.
async fn from_the_matroska_index(
    path: &Path,
    format: &str,
    track: TrackToRead,
) -> Option<Vec<Keyframe>> {
    if !is_matroska(format) {
        return None;
    }

    match matroska::read_keyframes(path, track.video_track_position).await {
        Ok(keyframes) => keyframes,
        Err(error) => {
            // The file's packets still say where its Keyframes are, at the cost of reading it
            tracing::event!(
                name: "library.keyframes.index_not_read",
                Level::WARN,
                file.path = %path.display(),
                exception.message = %format_args!("{error:#}"),
                "couldn't read a Matroska file's index, so its packets are read instead",
            );
            None
        }
    }
}

/// Returns whether the file is a Matroska one, which a `WebM` one also is: both write the same index.
fn is_matroska(format: &str) -> bool {
    format
        .split(',')
        .any(|name| name == "matroska" || name == "webm")
}

/// Returns the Keyframes that the stream's packets say, which ffprobe lists by reading the whole
/// file.
async fn from_the_packets(path: &Path, stream_index: i32) -> anyhow::Result<Vec<Keyframe>> {
    let file_size = tokio::fs::metadata(path)
        .await
        .context("failed to measure the video")?
        .len();

    let mut read: Vec<PacketKeyframe> = Vec::new();
    ffprobe::read_packets(path, stream_index, |packet| {
        if packet.is_keyframe
            && let Some(time) = packet.time
        {
            read.push(PacketKeyframe {
                time,
                position: packet.position,
                packet_bytes: 0,
            });
        }
        // The packets before the first Keyframe belong to no Keyframe: the Player can't cut there
        if let Some(keyframe) = read.last_mut() {
            keyframe.packet_bytes = keyframe.packet_bytes.saturating_add(packet.size);
        }
    })
    .await?;

    Ok(keyframes_of(&read, file_size))
}

/// A Keyframe as the packets give it: when it shows, where it starts in the file, when the format
/// says, and the bytes its own stream takes up to the next Keyframe.
struct PacketKeyframe {
    time: Duration,
    position: Option<u64>,
    packet_bytes: u64,
}

/// Returns the Keyframes the packets read make, each with the bytes of the file it starts.
///
/// A Keyframe's bytes are those of the file up to the next one, the other streams' included, as
/// the Matroska index counts them. A format that says where its packets sit in the file is the
/// only one that can be counted that way, so for the others, a Keyframe's bytes are its own
/// stream's.
fn keyframes_of(read: &[PacketKeyframe], file_size: u64) -> Vec<Keyframe> {
    read.iter()
        .enumerate()
        .map(|(place, keyframe)| {
            let next_position = match read.get(place + 1) {
                Some(next) => next.position,
                None => Some(file_size),
            };
            let bytes = keyframe
                .position
                .zip(next_position)
                .map(|(start, end)| end.saturating_sub(start))
                .filter(|bytes| *bytes > 0)
                .unwrap_or(keyframe.packet_bytes);
            Keyframe {
                time: keyframe.time,
                bytes,
            }
        })
        .collect()
}

/// Returns the Keyframes in order, each after the one before.
///
/// A file can list a Keyframe before the one it follows, such as when its streams start at
/// different times. The Player cuts from one Keyframe to the next, so one that goes back only
/// adds its bytes to the Keyframe before it.
fn in_time_order(keyframes: Vec<Keyframe>) -> Vec<Keyframe> {
    let mut in_order: Vec<Keyframe> = Vec::with_capacity(keyframes.len());
    for keyframe in keyframes {
        match in_order.last_mut() {
            Some(previous) if keyframe.time <= previous.time => {
                previous.bytes = previous.bytes.saturating_add(keyframe.bytes);
            }
            _ => in_order.push(keyframe),
        }
    }
    in_order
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

    /// Returns a Keyframe as the packets give it, at this second, at this place in the file.
    fn packet_keyframe(seconds: f64, position: Option<u64>, packet_bytes: u64) -> PacketKeyframe {
        PacketKeyframe {
            time: Duration::from_secs_f64(seconds),
            position,
            packet_bytes,
        }
    }

    #[test]
    fn counts_the_bytes_of_the_file_a_keyframe_starts() {
        let read = [
            packet_keyframe(0.0, Some(1_000), 400),
            packet_keyframe(6.0, Some(9_000), 700),
        ];

        let keyframes = keyframes_of(&read, 20_000);

        // Up to the next Keyframe, then to the end of the file
        assert_eq!(keyframes, [keyframe(0.0, 8_000), keyframe(6.0, 11_000)]);
    }

    #[test]
    fn counts_the_packets_of_a_file_that_says_nowhere_they_sit() {
        let read = [
            packet_keyframe(0.0, None, 400),
            packet_keyframe(6.0, None, 700),
        ];

        let keyframes = keyframes_of(&read, 20_000);

        assert_eq!(keyframes, [keyframe(0.0, 400), keyframe(6.0, 700)]);
    }

    #[test]
    fn keeps_the_keyframes_in_order() {
        let keyframes = vec![
            keyframe(0.0, 100),
            keyframe(6.0, 200),
            // Before the Keyframe it follows, which takes its bytes
            keyframe(5.0, 50),
            keyframe(12.0, 300),
        ];

        let in_order = in_time_order(keyframes);

        assert_eq!(
            in_order,
            [keyframe(0.0, 100), keyframe(6.0, 250), keyframe(12.0, 300)]
        );
    }

    #[test]
    fn reads_the_index_of_matroska_and_webm_files_only() {
        assert!(is_matroska("matroska,webm"));
        assert!(is_matroska("webm"));
        assert!(!is_matroska("mov,mp4,m4a,3gp,3g2,mj2"));
        assert!(!is_matroska("mpegts"));
    }
}
