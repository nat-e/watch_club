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
use mp4parse::{MediaContext, TimeOffsetVersion, Track, TrackType};

use super::{Frame, Keyframe, VideoTrackPlace, as_f64, file::FileReader, keyframes_of};

/// The header of a box: how long it is, then what it is
const BOX_HEADER_LENGTH: u64 = 8;

/// The longest `moov` this module reads. A long film's is a few megabytes, as it holds a few
/// numbers per frame, so one far larger is a file WatchClub skips rather than load
const MOOV_MAX_LENGTH: u64 = 128 * 1024 * 1024;

/// Returns the Keyframes of the video track at this place among the file's video tracks, with the
/// bytes of its own frames each one holds, up to the next.
///
/// It gives none for a file whose sample tables hold no frame of the track, as a fragmented MP4's
/// don't, and fails when the file keeps no sample table of it at all.
pub(super) fn read_keyframes(
    path: &Path,
    video_track: VideoTrackPlace,
) -> anyhow::Result<Vec<Keyframe>> {
    let moov = read_moov(path)?;
    let movie =
        mp4parse::read_mp4(&mut Cursor::new(moov)).context("failed to read the moov box")?;

    let video_tracks: Vec<&Track> = movie
        .tracks
        .iter()
        .filter(|track| track.track_type == TrackType::Video)
        .collect();
    let track = video_track.among(&video_tracks)?;

    Ok(keyframes_of(frames_of(track, &movie)?))
}

/// Returns the file's `moov` box, header included, which holds the sample tables of its tracks.
///
/// A file writes its `moov` before or after its frames, so the top-level boxes are walked with
/// seeks: the frames themselves are never read. It fails when the file holds no `moov`, and when
/// its own is longer than WatchClub reads: a part of it would leave out tracks the file holds.
fn read_moov(path: &Path) -> anyhow::Result<Vec<u8>> {
    let file = FileReader::open(path)?;

    let mut position = 0;
    while position < file.size {
        let (name, length) = read_box_header(&file, position)?;
        anyhow::ensure!(
            length >= BOX_HEADER_LENGTH,
            "the file holds a box of no size"
        );

        if name == *b"moov" {
            anyhow::ensure!(length <= MOOV_MAX_LENGTH, "the file's moov box is too long");
            return file.read_at(position, length);
        }
        position = position.saturating_add(length);
    }

    anyhow::bail!("the file holds no moov box")
}

/// Returns what the header of the box at this place in the file says: what it is, such as `moov`,
/// and how long it is, header included.
///
/// A box longer than 4 GB writes its length after its name instead, and one that runs to the end
/// of the file writes none.
fn read_box_header(file: &FileReader, position: u64) -> anyhow::Result<([u8; 4], u64)> {
    let header = file
        .read_at(position, BOX_HEADER_LENGTH)
        .context("the file ends in the middle of a box")?;
    let (length, name) = header.split_at(4);

    let length = u64::from(u32::from_be_bytes(
        length.try_into().expect("a header holds 8 bytes"),
    ));
    let length = match length {
        0 => file.size.saturating_sub(position),
        1 => {
            let extended = file.read_at(position + BOX_HEADER_LENGTH, 8)?;
            u64::from_be_bytes(extended.try_into().expect("8 bytes were read"))
        }
        length => length,
    };

    Ok((name.try_into().expect("a header holds 8 bytes"), length))
}

/// Returns the track's frames, in the order the file holds them, each with when it shows, its
/// bytes and whether it's a Keyframe.
///
/// A track without a sync sample table starts at every frame, as a video of Keyframes alone does.
fn frames_of(track: &Track, movie: &MediaContext) -> anyhow::Result<Vec<Frame>> {
    let times = SampleTimes::of(track, movie)?;
    let sample_sizes = track
        .stsz
        .as_ref()
        .context("the file holds no sample table of its video")?;

    // A file writes one size for every frame, or a single one when they all take the same
    let sizes: Box<dyn Iterator<Item = u64>> = if sample_sizes.sample_size > 0 {
        Box::new(iter::repeat(u64::from(sample_sizes.sample_size)))
    } else {
        Box::new(sample_sizes.sample_sizes.iter().copied().map(u64::from))
    };
    let mut sync_samples = track
        .stss
        .as_ref()
        .map(|sync_samples| sync_samples.samples.iter().copied().peekable());

    let frames = composition_times(track)
        .zip(sizes)
        .enumerate()
        .map(|(place, (composition_time, bytes))| {
            // The sample tables number a track's frames from 1
            let number = u32::try_from(place + 1).unwrap_or(u32::MAX);
            Frame {
                is_keyframe: match sync_samples.as_mut() {
                    Some(sync_samples) => sync_samples.next_if_eq(&number).is_some(),
                    None => true,
                },
                time: times.time_of(composition_time),
                bytes,
            }
        })
        .collect();
    Ok(frames)
}

/// Returns when each frame of the track shows, in its time units, in the order the file holds
/// them.
///
/// The tables count a run of frames at a time: how long each frame of the run lasts, and for a
/// video whose frames are held in another order than they show, how long each one waits before it
/// shows. The frames a track writes no such wait for show as they're decoded.
fn composition_times(track: &Track) -> impl Iterator<Item = i64> {
    let durations = track
        .stts
        .iter()
        .flat_map(|table| &table.samples)
        .flat_map(|run| iter::repeat_n(i64::from(run.sample_delta), run.sample_count as usize));
    let waits = track
        .ctts
        .iter()
        .flat_map(|table| &table.samples)
        .flat_map(|run| {
            let wait = match run.time_offset {
                TimeOffsetVersion::Version0(wait) => i64::from(wait),
                TimeOffsetVersion::Version1(wait) => i64::from(wait),
            };
            iter::repeat_n(wait, run.sample_count as usize)
        })
        .chain(iter::repeat(0));

    durations
        .scan(0_i64, |decode_time, duration| {
            let decodes_at = *decode_time;
            *decode_time = decode_time.saturating_add(duration);
            Some(decodes_at)
        })
        .zip(waits)
        .map(|(decodes_at, wait)| decodes_at.saturating_add(wait))
}

/// What turns a frame's time into the time the Player seeks to: the units the file counts in, and
/// the edit list, which trims the start of a track and can delay it.
struct SampleTimes {
    /// Units of the track's times per second
    timescale: f64,
    /// When the track starts, in its units: the first frame its edit list keeps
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

        // An edit list cuts the track at a time of its own, between two frames when a file was
        // trimmed. ffmpeg then starts it at the first frame that shows at or after that time,
        // which is where the Player's own ffmpeg seeks to
        let cut_at = i64::try_from(track.media_time.map_or(0, |time| time.0)).unwrap_or(i64::MAX);
        let starts_at = composition_times(track)
            .filter(|time| *time >= cut_at)
            .min()
            .unwrap_or(cut_at);

        Ok(Self {
            timescale: as_f64(timescale),
            starts_at,
            delay,
        })
    }

    /// Returns when the frame shows in the file's own times, which ffprobe reads the same way:
    /// from the first frame the track's edit list keeps, after the wait it can start with.
    fn time_of(&self, composition_time: i64) -> Duration {
        let seconds =
            as_f64(composition_time.saturating_sub(self.starts_at)) / self.timescale + self.delay;
        Duration::try_from_secs_f64(seconds.max(0.0)).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use tempfile::{NamedTempFile, TempDir};

    use super::{super::test_videos, *};

    /// The video track of a file that holds one
    const ONLY_VIDEO_TRACK: VideoTrackPlace = VideoTrackPlace {
        position: 0,
        count: 1,
    };

    /// Returns when each Keyframe shows.
    fn times(keyframes: &[Keyframe]) -> Vec<Duration> {
        keyframes.iter().map(|keyframe| keyframe.time).collect()
    }

    #[test]
    fn reads_what_the_frames_of_the_video_say_of_its_keyframes() {
        let folder = TempDir::new().unwrap();
        let path = test_videos::write(folder.path(), "video.mp4", 4, &[]);

        let keyframes = read_keyframes(&path, ONLY_VIDEO_TRACK).unwrap();

        // The index says what the frames do: when each Keyframe shows, and the bytes of the
        // video's own frames, which are a part of the file
        let (keyframe_times, video_bytes) = test_videos::packets(&path);
        assert_eq!(times(&keyframes), keyframe_times);
        let bytes: u64 = keyframes.iter().map(|keyframe| keyframe.bytes).sum();
        assert_eq!(bytes, video_bytes);
        assert!(bytes < std::fs::metadata(&path).unwrap().len());
    }

    #[test]
    fn reads_a_file_whose_moov_comes_before_its_frames() {
        let folder = TempDir::new().unwrap();
        let in_front = test_videos::write(
            folder.path(),
            "faststart.mp4",
            2,
            &["-movflags", "+faststart"],
        );

        let keyframes = read_keyframes(&in_front, ONLY_VIDEO_TRACK).unwrap();

        let (keyframe_times, _) = test_videos::packets(&in_front);
        assert_eq!(times(&keyframes), keyframe_times);
    }

    #[test]
    fn reads_a_file_whose_edit_list_trims_its_start() {
        let folder = TempDir::new().unwrap();
        // A file cut between two frames: its edit list starts at a time no frame shows at, and
        // ffmpeg starts it at the first frame that follows
        let whole = test_videos::write(folder.path(), "whole.mp4", 4, &[]);
        let trimmed = folder.path().join("trimmed.mp4");
        test_videos::copy_from(&whole, &trimmed, "1.35");

        let keyframes = read_keyframes(&trimmed, ONLY_VIDEO_TRACK).unwrap();

        let (keyframe_times, _) = test_videos::packets(&trimmed);
        assert_eq!(times(&keyframes), keyframe_times);
    }

    #[test]
    fn fails_for_a_file_whose_moov_is_too_long() {
        // A file that says its moov holds 200 MB: reading the part WatchClub reads would leave
        // out tracks it holds, so it's skipped like a file that indexes nothing
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(&box_header("ftyp", BOX_HEADER_LENGTH))
            .unwrap();
        file.write_all(&box_header("moov", 200 * 1024 * 1024))
            .unwrap();
        file.flush().unwrap();

        assert!(read_keyframes(file.path(), ONLY_VIDEO_TRACK).is_err());
    }

    /// The header of a box: how long it is, header included, then what it is
    fn box_header(name: &str, length: u64) -> Vec<u8> {
        let mut header = u32::try_from(length).unwrap().to_be_bytes().to_vec();
        header.extend(name.as_bytes());
        header
    }

    #[test]
    fn reads_no_keyframe_of_a_file_in_fragments() {
        let folder = TempDir::new().unwrap();
        // A fragmented MP4 keeps its frames' places in its fragments, and indexes nothing: its
        // sample tables are empty, so reading the Keyframes of such a file skips it
        let fragmented = test_videos::write(
            folder.path(),
            "fragmented.mp4",
            2,
            &["-movflags", "+frag_keyframe+empty_moov"],
        );

        let keyframes = read_keyframes(&fragmented, ONLY_VIDEO_TRACK).unwrap();

        assert_eq!(keyframes, []);
    }
}
