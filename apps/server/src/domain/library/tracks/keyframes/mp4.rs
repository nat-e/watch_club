//! The sample tables of an MP4: the tables in its `moov` box that say, for each frame of a track,
//! when it shows, how many bytes it takes and whether it's a Keyframe. Reading them reads the few
//! megabytes of the `moov`, where the frames themselves are the whole file.
//!
//! Mozilla's `mp4parse` reads the boxes, as Firefox does. It reads a file from its start, which
//! would read every frame of a file whose `moov` comes last, so this module finds the `moov` by
//! walking the top-level boxes with seeks, and hands it that box alone.
//!
//! A fragmented MP4 keeps its frames' places in its fragments rather than in its `moov`, so it
//! indexes nothing here, and its video is skipped.

use std::{io::Cursor, iter, path::Path, time::Duration};

use anyhow::Context;
use mp4parse::{CompositionOffsetBox, MediaContext, TimeOffsetVersion, Track, TrackType};

use super::{Keyframe, VideoTrackPlace, file::FileReader};

/// The header of a box: how long it is, then what it is
const BOX_HEADER_LENGTH: u64 = 8;

/// The longest `moov` this module reads into memory. A long film's is a few megabytes, as it holds
/// a few numbers per frame, so one far larger is a file WatchClub would rather skip than load
const MOOV_MAX_LENGTH: u64 = 128 * 1024 * 1024;

/// Returns the Keyframes of the video track at this place among the file's video tracks, with the
/// bytes of its own frames each one holds, up to the next.
///
/// It fails when the file holds no sample table of the track, as a fragmented MP4 doesn't.
pub(super) async fn read_keyframes(
    path: &Path,
    video_track: VideoTrackPlace,
) -> anyhow::Result<Vec<Keyframe>> {
    let moov = read_moov(path).await?;
    let movie =
        mp4parse::read_mp4(&mut Cursor::new(moov)).context("failed to read the moov box")?;

    let video_tracks: Vec<&Track> = movie
        .tracks
        .iter()
        .filter(|track| track.track_type == TrackType::Video)
        .collect();
    let track = video_track
        .among(&video_tracks)
        .context("the file holds other video tracks than ffprobe found")?;

    keyframes_of(track, &movie)
}

/// Returns the file's `moov` box, header included, which holds the sample tables of its tracks.
///
/// A file writes its `moov` before or after its frames, so the top-level boxes are walked with
/// seeks: the frames themselves are never read.
async fn read_moov(path: &Path) -> anyhow::Result<Vec<u8>> {
    let mut file = FileReader::open(path).await?;

    let mut position = 0;
    while position < file.size {
        let header = file.read_at(position, 8).await?;
        let (name, length) = read_box_header(&mut file, &header, position).await?;
        anyhow::ensure!(
            length >= BOX_HEADER_LENGTH,
            "the file holds a box of no size"
        );

        if name == *b"moov" {
            return file.read_at(position, length.min(MOOV_MAX_LENGTH)).await;
        }
        position = position.saturating_add(length);
    }

    anyhow::bail!("the file holds no moov box")
}

/// Returns what a box's header says: what it is, such as `moov`, and how long it is, header
/// included.
///
/// A box longer than 4 GB writes its length after its name instead, and one that runs to the end
/// of the file writes none.
async fn read_box_header(
    file: &mut FileReader,
    header: &[u8],
    position: u64,
) -> anyhow::Result<([u8; 4], u64)> {
    let name: [u8; 4] = header[4..8].try_into().expect("a header holds 8 bytes");
    let length = u64::from(u32::from_be_bytes(
        header[..4].try_into().expect("a header holds 8 bytes"),
    ));

    let length = match length {
        0 => file.size.saturating_sub(position),
        1 => {
            let extended = file.read_at(position + BOX_HEADER_LENGTH, 8).await?;
            u64::from_be_bytes(extended.try_into().expect("8 bytes were read"))
        }
        length => length,
    };
    Ok((name, length))
}

/// Returns the track's Keyframes, in the order its frames are held, each with the bytes of the
/// frames it starts, up to the next one.
///
/// A track without a sync sample table starts at every frame, as a video of Keyframes alone does.
fn keyframes_of(track: &Track, movie: &MediaContext) -> anyhow::Result<Vec<Keyframe>> {
    let times = SampleTimes::of(track, movie)?;
    let sample_table = track
        .stts
        .as_ref()
        .zip(track.stsz.as_ref())
        .context("the file holds no sample table of its video")?;
    let (sample_durations, sample_sizes) = sample_table;

    // The tables count a run of frames at a time, where the Keyframes are one frame in many
    let durations = sample_durations
        .samples
        .iter()
        .flat_map(|run| iter::repeat_n(i64::from(run.sample_delta), run.sample_count as usize));
    let sizes: Box<dyn Iterator<Item = u64>> = if sample_sizes.sample_size > 0 {
        Box::new(iter::repeat(u64::from(sample_sizes.sample_size)))
    } else {
        Box::new(sample_sizes.sample_sizes.iter().copied().map(u64::from))
    };
    let composition_offsets = CompositionOffsets::of(track.ctts.as_ref());
    let mut sync_samples = track
        .stss
        .as_ref()
        .map(|sync_samples| sync_samples.samples.iter().copied().peekable());

    let mut keyframes: Vec<Keyframe> = Vec::new();
    let mut decode_time: i64 = 0;
    for (place, ((duration, size), offset)) in
        durations.zip(sizes).zip(composition_offsets).enumerate()
    {
        // The sample tables number a track's frames from 1
        let number = u32::try_from(place + 1).unwrap_or(u32::MAX);
        let is_keyframe = match sync_samples.as_mut() {
            Some(sync_samples) => sync_samples.next_if_eq(&number).is_some(),
            None => true,
        };
        if is_keyframe {
            keyframes.push(Keyframe {
                time: times.time_of(decode_time.saturating_add(offset)),
                bytes: 0,
            });
        }

        // The frames before the first Keyframe belong to no Keyframe: the Player can't cut there
        if let Some(keyframe) = keyframes.last_mut() {
            keyframe.bytes = keyframe.bytes.saturating_add(size);
        }
        decode_time = decode_time.saturating_add(duration);
    }

    anyhow::ensure!(
        !keyframes.is_empty(),
        "the file's sample tables hold none of its video"
    );
    Ok(keyframes)
}

/// How long each frame of a track waits before it shows, one frame at a time: a video whose frames
/// are held in another order than they show writes one offset per run of frames, and the others
/// write none at all.
struct CompositionOffsets<'track> {
    runs: std::slice::Iter<'track, mp4parse::TimeOffset>,
    /// The offset of the run being walked, and how many of its frames are left
    offset: i64,
    frames_left: u32,
}

/// What turns a frame's time into the time the Player seeks to: the units the file counts in, and
/// the edit list, which trims the start of a track and can delay it.
struct SampleTimes {
    /// Units of the track's times per second
    timescale: f64,
    /// The units cut from the start of the track
    starts_at: i64,
    /// The seconds the track waits before it starts
    delay: f64,
}

impl SampleTimes {
    fn of(track: &Track, movie: &MediaContext) -> anyhow::Result<Self> {
        let timescale = track
            .timescale
            .map(|timescale| timescale.0)
            .filter(|timescale| *timescale > 0)
            .context("the file says no timescale for its video")?;
        let movie_timescale = movie
            .timescale
            .map(|timescale| timescale.0)
            .filter(|timescale| *timescale > 0);

        // An edit list can start a track with a stretch of nothing, counted in the movie's units
        let empty = track
            .empty_duration
            .map(|empty| empty.0)
            .unwrap_or_default();
        let delay = match movie_timescale {
            Some(movie_timescale) => as_f64(empty) / as_f64(movie_timescale),
            None => 0.0,
        };

        Ok(Self {
            timescale: as_f64(timescale),
            starts_at: i64::try_from(track.media_time.map_or(0, |time| time.0)).unwrap_or(i64::MAX),
            delay,
        })
    }

    /// Returns when the frame shows, as ffmpeg's `-ss` counts it: from the start of the track as
    /// its edit list cuts it.
    fn time_of(&self, composition_time: i64) -> Duration {
        let seconds =
            as_f64(composition_time.saturating_sub(self.starts_at)) / self.timescale + self.delay;
        Duration::try_from_secs_f64(seconds.max(0.0)).unwrap_or_default()
    }
}

impl<'track> CompositionOffsets<'track> {
    fn of(table: Option<&'track CompositionOffsetBox>) -> Self {
        Self {
            runs: table.map_or([].iter(), |table| table.samples.as_slice().iter()),
            offset: 0,
            frames_left: 0,
        }
    }
}

impl Iterator for CompositionOffsets<'_> {
    type Item = i64;

    /// Returns how long the next frame waits before it shows, which is nothing once the runs are
    /// walked: the frames a track doesn't write an offset for show when they're decoded.
    fn next(&mut self) -> Option<i64> {
        while self.frames_left == 0 {
            let Some(run) = self.runs.next() else {
                return Some(0);
            };
            self.offset = match run.time_offset {
                TimeOffsetVersion::Version0(offset) => i64::from(offset),
                TimeOffsetVersion::Version1(offset) => i64::from(offset),
            };
            self.frames_left = run.sample_count;
        }

        self.frames_left -= 1;
        Some(self.offset)
    }
}

/// Returns the number as one to count times with.
#[expect(
    clippy::cast_precision_loss,
    reason = "a file's times are far below 2^53 units"
)]
fn as_f64(number: impl Into<i128>) -> f64 {
    number.into() as f64
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::{super::test_videos, *};

    /// The video track of a file that holds one
    const ONLY_VIDEO_TRACK: VideoTrackPlace = VideoTrackPlace {
        position: 0,
        count: 1,
    };

    #[tokio::test]
    async fn reads_what_the_frames_of_the_video_say_of_its_keyframes() {
        let folder = TempDir::new().unwrap();
        let path = test_videos::write(folder.path(), "video.mp4", 4, &[]);

        let keyframes = read_keyframes(&path, ONLY_VIDEO_TRACK).await.unwrap();

        // The index says what the frames do: when each Keyframe shows, and the bytes of the
        // video's own frames, which are a part of the file
        let (keyframe_times, video_bytes) = test_videos::packets(&path);
        let times: Vec<Duration> = keyframes.iter().map(|keyframe| keyframe.time).collect();
        assert_eq!(times, keyframe_times);
        let bytes: u64 = keyframes.iter().map(|keyframe| keyframe.bytes).sum();
        assert_eq!(bytes, video_bytes);
        assert!(bytes < std::fs::metadata(&path).unwrap().len());
    }

    #[tokio::test]
    async fn reads_a_file_whose_moov_comes_before_its_frames() {
        let folder = TempDir::new().unwrap();
        let in_front = test_videos::write(
            folder.path(),
            "faststart.mp4",
            2,
            &["-movflags", "+faststart"],
        );

        let keyframes = read_keyframes(&in_front, ONLY_VIDEO_TRACK).await.unwrap();

        let (keyframe_times, _) = test_videos::packets(&in_front);
        let times: Vec<Duration> = keyframes.iter().map(|keyframe| keyframe.time).collect();
        assert_eq!(times, keyframe_times);
    }

    #[tokio::test]
    async fn fails_for_a_file_in_fragments() {
        let folder = TempDir::new().unwrap();
        // A fragmented MP4 keeps its frames' places in its fragments, and indexes nothing
        let fragmented = test_videos::write(
            folder.path(),
            "fragmented.mp4",
            2,
            &["-movflags", "+frag_keyframe+empty_moov"],
        );

        assert!(read_keyframes(&fragmented, ONLY_VIDEO_TRACK).await.is_err());
    }
}
