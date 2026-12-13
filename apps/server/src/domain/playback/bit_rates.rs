//! What a Quality needs of a connection: the peak bit rate of its segments, and its average over
//! the file. The master playlist states both, so that players pick the Quality their connection
//! carries and switch when it changes.
//!
//! A re-encoded Quality holds what ffmpeg encodes it at: a bit rate it targets over the file, and
//! the cap a segment can reach. The Original's is measured from the bytes of video its Keyframes
//! hold, which the import read from the file's index.

use std::{ops::Add, time::Duration};

use super::segments::Segments;
use crate::domain::library::tracks::Keyframe;

/// The shortest and longest run of segments the peak is measured over, as a share of the target
/// duration: what RFC 8216 asks `BANDWIDTH` to state, and about what a player downloads before it
/// decides its connection can't keep up
const SHORTEST_PEAK_RUN: f64 = 0.5;
const LONGEST_PEAK_RUN: f64 = 1.5;

/// What a stream needs of a connection, in bits per second.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BitRates {
    /// The most any stretch a player downloads needs, which `BANDWIDTH` states
    pub(super) peak: i64,
    /// What the whole file averages, which `AVERAGE-BANDWIDTH` states
    pub(super) average: i64,
}

impl BitRates {
    /// The bit rates of a stream that holds one rate throughout, such as an Audio Track.
    pub(super) const fn steady(bit_rate: i64) -> Self {
        Self {
            peak: bit_rate,
            average: bit_rate,
        }
    }

    /// The bit rates of a re-encoded Quality, from the bit rate ffmpeg targets over the file with
    /// `-b:v`: its `-maxrate` lets a segment run a fifth above that.
    pub(super) const fn encoded(target_bit_rate: i64) -> Self {
        Self {
            peak: target_bit_rate.saturating_add(target_bit_rate / 5),
            average: target_bit_rate,
        }
    }
}

/// Adds up what two streams need together, such as a Quality's video and the audio it plays with.
impl Add for BitRates {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            peak: self.peak.saturating_add(other.peak),
            average: self.average.saturating_add(other.average),
        }
    }
}

/// Returns what the Original needs of a connection, from the bytes of video each Keyframe holds,
/// or None when they hold none, such as a video whose index counted nothing.
///
/// A Matroska file's bytes are an estimate, which counts the other tracks in when the file doesn't
/// state what they take, so its Original can look heavier than it is.
pub(super) fn of_original(keyframes: &[Keyframe], duration: Duration) -> Option<BitRates> {
    let segments = Segments::of_keyframes(keyframes, duration);
    let bytes = segment_bytes(&segments, keyframes);

    let total: u64 = bytes.iter().copied().fold(0_u64, u64::saturating_add);
    let seconds = duration.as_secs_f64();
    if total == 0 || seconds <= 0.0 {
        return None;
    }

    let average = bits_per_second(total, seconds);
    Some(BitRates {
        // A video shorter than half a target duration holds no run to measure a peak over
        peak: peak_bit_rate(&segments, &bytes).unwrap_or(average),
        average,
    })
}

/// Returns how many bytes of video each segment holds, from the Keyframes that play in it.
fn segment_bytes(segments: &Segments, keyframes: &[Keyframe]) -> Vec<u64> {
    let mut keyframes = keyframes.iter().peekable();
    let mut bytes = Vec::with_capacity(segments.count());

    for number in 0..segments.count() {
        // The Keyframes before the next segment starts, and in the last segment every one left,
        // such as a Keyframe past a duration its file understates
        let next_segment_starts = segments.start(number + 1);
        let mut held = 0_u64;
        while let Some(&keyframe) = keyframes.peek() {
            if next_segment_starts.is_some_and(|start| keyframe.time.as_secs_f64() >= start) {
                break;
            }
            held = held.saturating_add(keyframe.bytes);
            keyframes.next();
        }

        bytes.push(held);
    }

    bytes
}

/// Returns the highest bit rate of a run of segments lasting between half and one and a half
/// target durations, or None for a video that holds no such run.
#[expect(
    clippy::cast_precision_loss,
    reason = "a target duration is seconds, which an f64 counts exactly"
)]
fn peak_bit_rate(segments: &Segments, segment_bytes: &[u64]) -> Option<i64> {
    let target_duration = segments.target_duration() as f64;
    let mut peak: Option<i64> = None;

    for first in 0..segments.count() {
        let run_starts = segments.start(first).unwrap_or_default();
        let mut bytes = 0_u64;

        for (number, segment) in segment_bytes.iter().enumerate().skip(first) {
            bytes = bytes.saturating_add(*segment);
            let seconds = segments.end(number) - run_starts;
            if seconds > LONGEST_PEAK_RUN * target_duration {
                break;
            }
            if seconds >= SHORTEST_PEAK_RUN * target_duration {
                peak = peak.max(Some(bits_per_second(bytes, seconds)));
            }
        }
    }

    peak
}

/// Returns what this many bytes over this many seconds play at, in bits per second.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "a film's bytes and bit rate are far short of what an f64 counts exactly"
)]
fn bits_per_second(bytes: u64, seconds: f64) -> i64 {
    ((bytes as f64) * 8.0 / seconds).round() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Keyframe every 6 seconds, so that each one is a segment of its own.
    fn every_six_seconds(bytes: &[u64]) -> (Vec<Keyframe>, Duration) {
        let keyframes = bytes
            .iter()
            .enumerate()
            .map(|(number, &bytes)| Keyframe {
                time: Duration::from_secs(u64::try_from(number).unwrap() * 6),
                bytes,
            })
            .collect();
        (
            keyframes,
            Duration::from_secs(u64::try_from(bytes.len()).unwrap() * 6),
        )
    }

    #[test]
    fn averages_the_video_over_its_duration() {
        let bytes = vec![750_000; 10];
        let (keyframes, duration) = every_six_seconds(&bytes);

        let measured = of_original(&keyframes, duration).unwrap();

        // 750 kB every 6 seconds is a megabit a second
        assert_eq!(measured.average, 1_000_000);
    }

    #[test]
    fn peaks_where_the_video_holds_the_most_bytes() {
        // A burst in the middle, three times what the rest of the film takes
        let mut bytes = vec![750_000; 10];
        bytes[5] = 2_250_000;
        let (keyframes, duration) = every_six_seconds(&bytes);

        let measured = of_original(&keyframes, duration).unwrap();

        assert_eq!(measured.peak, 3_000_000);
        assert!(measured.average < measured.peak, "{measured:?}");
    }

    #[test]
    fn counts_every_keyframe_of_a_segment() {
        // Three Keyframes a segment: the cuts only fall on those every 6 seconds
        let keyframes: Vec<Keyframe> = [0, 2, 4, 6, 8, 10]
            .into_iter()
            .map(|seconds| Keyframe {
                time: Duration::from_secs(seconds),
                bytes: 250_000,
            })
            .collect();

        let measured = of_original(&keyframes, Duration::from_secs(12)).unwrap();

        assert_eq!(measured.average, 1_000_000);
        assert_eq!(measured.peak, 1_000_000);
    }

    #[test]
    fn measures_a_video_shorter_than_a_run_from_its_average() {
        let keyframes = [Keyframe {
            time: Duration::ZERO,
            bytes: 250_000,
        }];

        let measured = of_original(&keyframes, Duration::from_secs(2)).unwrap();

        assert_eq!(measured.peak, measured.average);
        assert_eq!(measured.average, 1_000_000);
    }

    #[test]
    fn measures_nothing_from_a_video_without_bytes() {
        let bytes = vec![0; 4];
        let (keyframes, duration) = every_six_seconds(&bytes);

        assert_eq!(of_original(&keyframes, duration), None);
        assert_eq!(of_original(&[], duration), None);
    }

    #[test]
    fn counts_the_bytes_past_a_duration_a_file_understates() {
        // Its last Keyframe starts after the duration its file states, so no segment starts there
        let keyframes = [
            Keyframe {
                time: Duration::from_secs(0),
                bytes: 750_000,
            },
            Keyframe {
                time: Duration::from_secs(6),
                bytes: 750_000,
            },
            Keyframe {
                time: Duration::from_secs_f64(12.5),
                bytes: 750_000,
            },
        ];

        let measured = of_original(&keyframes, Duration::from_secs(12)).unwrap();

        assert_eq!(measured.average, 1_500_000);
    }
}
