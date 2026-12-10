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

/// What a run encodes it at, in bits per second
pub(super) const BIT_RATE: i64 = 160_000;

/// How RFC 6381 names it, which the master playlist writes beside each Quality's video
pub(super) const CODECS: &str = "mp4a.40.2";
