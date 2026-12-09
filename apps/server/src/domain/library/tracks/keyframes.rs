//! The Keyframes of a video: where the Player can cut it, and how many bytes each cut holds.
//!
//! A Matroska file indexes its Keyframes, which reading its index gives in a moment. Any other
//! file says where they are in its packets, which ffprobe only lists by reading the whole file.
//! The Player needs them all before it streams a Media File, so an import reads them once.

mod matroska;

use std::{path::Path, time::Duration};

use anyhow::Context;
use tracing::Level;

use super::{Keyframe, VideoTrack, ffprobe, ffprobe::Probe};

/// Which of a file's video tracks to read the Keyframes of, as a Matroska index names it: its
/// place among them, and how many ffprobe found, which says whether the places can be trusted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct VideoTrackPlace {
    position: usize,
    count: usize,
}

/// Returns the track's Keyframes, in order: those the file's Matroska index lists, else those its
/// packets say, which reads the whole file.
///
/// It fails when the file has no Keyframe, as no Player could cut it, and when reading its
/// packets fails.
pub(super) async fn read(
    path: &Path,
    probe: &Probe,
    track: &VideoTrack,
) -> anyhow::Result<Vec<Keyframe>> {
    let mut keyframes = match from_the_matroska_index(path, probe, track).await {
        Some(keyframes) => keyframes,
        None => from_the_packets(path, track.stream_index).await?,
    };

    in_time_order(&mut keyframes);
    anyhow::ensure!(!keyframes.is_empty(), "the video has no Keyframe");
    Ok(keyframes)
}

/// Returns the Keyframes the file's Matroska index lists, or None when the file isn't a Matroska
/// one, has no index of the track, or has an index that can't be read.
async fn from_the_matroska_index(
    path: &Path,
    probe: &Probe,
    track: &VideoTrack,
) -> Option<Vec<Keyframe>> {
    if !is_matroska(&probe.format.name) {
        return None;
    }

    match matroska::read_keyframes(path, video_track_place(probe, track)).await {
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

/// Returns where the Video Track is among the file's video tracks, which the Matroska index names
/// it by: Matroska numbers its tracks its own way.
///
/// ffprobe gives a stream for each of a Matroska file's tracks, in the order the file lists them,
/// so a video track's place is its stream's place among the video streams. Every one of them
/// counts, even those too damaged to make a Video Track, and the attached pictures of the file's
/// attachments count for none: they come after its tracks.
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

/// Returns whether the file is a Matroska one, as a `WebM` one is: both write the same index.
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

/// Leaves the Keyframes in order, each after the one before.
///
/// A file can list a Keyframe before the one it follows, such as when its streams start at
/// different times. The Player cuts from one Keyframe to the next, so one that goes back only
/// adds its bytes to the Keyframe before it.
fn in_time_order(keyframes: &mut Vec<Keyframe>) {
    keyframes.dedup_by(|later, kept| {
        let goes_back = later.time <= kept.time;
        if goes_back {
            kept.bytes = kept.bytes.saturating_add(later.bytes);
        }
        goes_back
    });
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
    fn reads_the_index_of_matroska_and_webm_files_only() {
        assert!(is_matroska("matroska,webm"));
        assert!(is_matroska("webm"));
        assert!(!is_matroska("mov,mp4,m4a,3gp,3g2,mj2"));
        assert!(!is_matroska("mpegts"));
    }
}
