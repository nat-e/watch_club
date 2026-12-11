//! What every Audio Track plays in: stereo AAC-LC at 48 kHz and 160 kbit/s, which every player
//! decodes.
//!
//! One definition, which the ffmpeg runs encode by, the master playlist names, and the Qualities'
//! bandwidth counts in. A rate of its own keeps one AAC frame grid whatever the file holds, so
//! that the segments of two runs line up.

/// How many channels a run mixes the track down to
pub(super) const CHANNELS: u32 = 2;

/// What a run resamples it to, in hertz
pub(super) const SAMPLE_RATE: u32 = 48_000;

/// How many samples one AAC frame holds
const FRAME_SAMPLES: u32 = 1_024;

/// What a run encodes it at, in bits per second
pub(super) const BIT_RATE: i64 = 160_000;

/// How RFC 6381 names it, which the master playlist writes beside each Quality's video
pub(super) const CODECS: &str = "mp4a.40.2";

/// Where a run may start a track's audio: a whole number of AAC frames from the file's first
/// frame.
///
/// Every run of an Audio Track starts on this grid, so the frames they encode fall at the same
/// times and their segments join without a gap or an overlap, whatever the file's own audio
/// frames hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FrameGridPoint {
    /// Samples at 48 kHz, counted from the file's first frame
    samples: i64,
}

impl FrameGridPoint {
    /// Returns the first grid point at or after this time, in seconds from the file's first frame.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a video lasts hours, far short of what an i64 of samples holds"
    )]
    pub(super) fn at_or_after(time: f64) -> Self {
        let frames_per_second = f64::from(SAMPLE_RATE) / f64::from(FRAME_SAMPLES);
        let frames = (time * frames_per_second).ceil().max(0.0);
        Self {
            samples: frames as i64 * i64::from(FRAME_SAMPLES),
        }
    }

    /// Returns when it is, in seconds from the file's first frame.
    #[expect(
        clippy::cast_precision_loss,
        reason = "a video lasts hours, far short of the samples an f64 counts exactly"
    )]
    pub(super) fn seconds(self) -> f64 {
        self.samples as f64 / f64::from(SAMPLE_RATE)
    }

    /// Returns how many samples at 48 kHz come before it, which `aresample` counts the start of a
    /// run's audio in.
    pub(super) const fn samples(self) -> i64 {
        self.samples
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_time_already_on_the_grid() {
        // 48 frames of 1024 samples
        let on_the_grid = f64::from(48 * FRAME_SAMPLES) / f64::from(SAMPLE_RATE);

        let grid_point = FrameGridPoint::at_or_after(on_the_grid);

        assert_eq!(grid_point.samples(), i64::from(48 * FRAME_SAMPLES));
        assert!((grid_point.seconds() - on_the_grid).abs() < 1e-9);
        assert_eq!(FrameGridPoint::at_or_after(0.0).samples(), 0);
    }

    #[test]
    fn rounds_up_to_the_next_frame() {
        let grid_point = FrameGridPoint::at_or_after(6.02);

        assert_eq!(grid_point.samples() % i64::from(FRAME_SAMPLES), 0);
        assert!(
            grid_point.seconds() > 6.02,
            "{grid_point:?} is after 6.02 s"
        );
        assert!(
            grid_point.seconds() - 6.02 < 0.022,
            "{grid_point:?} is within one frame",
        );
    }
}
