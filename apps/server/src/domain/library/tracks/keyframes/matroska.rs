//! The Matroska index: the Cues that a Matroska or `WebM` file writes so that players can seek in
//! it. They say when each Keyframe of a track shows and where it sits in the file, so reading them
//! gives a video's Keyframes in a moment, without reading the video itself.
//!
//! `mkv-element`'s `MatroskaView` reads the file's elements: the Segment's Info, Tracks and Cues,
//! jumping over its Clusters, where its frames sit, through its `SeekHead`. It reads the Segment's
//! other elements into memory on the way, its Attachments, Tags and Chapters, which are small
//! beside the frames: a cover picture or a font of a few megabytes.
//!
//! A file that breaks the Matroska rules, such as one whose Info leaves out the application that
//! wrote it, fails it. A file cut short, or written as it was recorded, gives it what it could
//! read, which holds no Cues. The import skips them all.
//!
//! The Cues give places in the file, where the frames of every track sit together, so a Keyframe's
//! bytes hold the other tracks too. The bit rates the file states take them out, when they're
//! worth trusting.

use std::{
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
    path::Path,
    time::Duration,
};

use anyhow::Context;
use mkv_element::{
    prelude::*,
    view::{MatroskaView, SegmentView},
};

use super::{Keyframe, Probe, VideoTrack, VideoTrackPlace, as_f64};

/// The jumps through a file that reading its index may take: one over its Clusters, and one per
/// element its reader steps over, where a thousand is already a file WatchClub would rather skip
const MAX_JUMPS: u32 = 1_000;

/// How far the bit rates a file states may be from the one its Cues count, as a share of it, for
/// them to say what each track takes up: ffmpeg keeps the tags of a track it re-encodes, which then
/// state a bit rate the file no longer holds
const STATED_BIT_RATES_TOLERANCE: f64 = 0.03;

/// What Matroska calls a video track
const VIDEO_TRACK_TYPE: u64 = 1;

/// The bit rates a file states, which say how much of its bytes is its video: its Cues give places
/// in the file, where every track's frames sit together.
///
/// `mkvmerge` and `MakeMKV` write each track's bit rate in the file, which ffprobe gives as the
/// track's bit rate or in a BPS tag. They're worth trusting only as a whole, which
/// `without_the_other_tracks` checks against the bytes the Cues count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct StatedBitRates {
    /// Where the file's times end, which the last Keyframe runs until
    times_end: Duration,
    /// Bits per second of every track that holds frames
    total: f64,
    /// Bits per second of the Default Video Track
    video: f64,
}

/// Returns the Keyframes that the file's Cues list for the video track at this place among its
/// video tracks, with the bytes of the video each one holds, which the bit rates the file states
/// take the other tracks out of.
///
/// It fails when the file indexes no Keyframe of the track, such as one written as it was recorded,
/// and when its elements can't be read.
pub(super) fn read_keyframes(
    path: &Path,
    video_track: VideoTrackPlace,
    bit_rates: Option<StatedBitRates>,
) -> anyhow::Result<Vec<Keyframe>> {
    let file = File::open(path).context("failed to open the video to read its index")?;
    let file_end = file
        .metadata()
        .context("failed to measure the video")?
        .len();

    let mut reader = BufReader::new(JumpingReader {
        file,
        jumps_left: MAX_JUMPS,
    });
    let view =
        MatroskaView::new(&mut reader).context("failed to read the file's Matroska elements")?;
    // A Matroska file holds one Segment, but for the rare ones linked together, whose first holds
    // the video ffprobe read
    let segment = view
        .segments
        .first()
        .context("the file holds no Matroska Segment")?;

    let keyframes = Index::of(segment, file_end).keyframes(video_track)?;
    Ok(video_bytes_of(&keyframes, bit_rates))
}

/// What the file says of its Keyframes, gathered from the elements the view read.
struct Index {
    /// The nanoseconds one unit of its times lasts
    timestamp_scale: u64,
    /// The number of each of its video tracks, in the order it lists them
    video_track_numbers: Vec<u64>,
    cues: Vec<Cue>,
    /// Where its Clusters end in the file: where the tracks' frames stop
    clusters_end: u64,
}

/// What the index says of one Keyframe of one track: when it shows, in the file's time units, and
/// where it starts in the file.
struct Cue {
    track_number: u64,
    time: u64,
    position: u64,
}

/// A Keyframe as the Cues give it: when it shows, and the bytes of the file it starts, up to the
/// next one, which hold every track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileKeyframe {
    time: Duration,
    file_bytes: u64,
}

impl Index {
    /// Returns what the Segment says of its Keyframes: its time scale, its video tracks, the Cue
    /// Points of each of their Keyframes, and where its Clusters end.
    fn of(segment: &SegmentView, file_end: u64) -> Self {
        let video_track_numbers = segment
            .tracks
            .iter()
            .flat_map(|tracks| &tracks.track_entry)
            .filter(|track| *track.track_type == VIDEO_TRACK_TYPE)
            .map(|track| *track.track_number)
            .collect();

        // The Cues write each place from the start of the Segment's content
        let cues = segment
            .cues
            .iter()
            .flat_map(|cues| &cues.cue_point)
            .flat_map(|point| cues_of(point, segment.segment_data_position))
            .collect();

        Self {
            timestamp_scale: *segment.info.timestamp_scale,
            video_track_numbers,
            cues,
            clusters_end: clusters_end(segment, file_end),
        }
    }

    /// Returns the Keyframes of the video track at this place among the file's video tracks, with
    /// the bytes of the file each one starts.
    ///
    /// It fails when the index lists no Keyframe of the track.
    fn keyframes(&self, video_track: VideoTrackPlace) -> anyhow::Result<Vec<FileKeyframe>> {
        let track_number = *video_track.among(&self.video_track_numbers)?;
        let mut cues: Vec<&Cue> = self
            .cues
            .iter()
            .filter(|cue| cue.track_number == track_number)
            .collect();
        // A file can list its Cues in any order, and list two for one moment of the video. The
        // bytes of a Keyframe run to the next Cue's place in the file, so two Cues of one moment
        // would leave the first of them with next to nothing, which the stated bit rates would
        // then take more than everything out of: the file's whole estimate would go
        cues.sort_by_key(|cue| (cue.time, cue.position));
        cues.dedup_by_key(|cue| cue.time);
        anyhow::ensure!(!cues.is_empty(), "the file's Cues hold none of its video");

        let keyframes = cues
            .iter()
            .enumerate()
            .map(|(place, cue)| {
                // The index says where each Keyframe starts in the file, so its bytes are those up
                // to the next one, the other tracks' included: a Matroska file interleaves them,
                // and says nowhere how many bytes each of them takes
                let next_position = cues
                    .get(place + 1)
                    .map_or(self.clusters_end, |next| next.position);
                FileKeyframe {
                    time: Duration::from_nanos(cue.time.saturating_mul(self.timestamp_scale)),
                    file_bytes: next_position.saturating_sub(cue.position),
                }
            })
            .collect();
        Ok(keyframes)
    }
}

/// Returns where each track's Keyframe of this Cue Point starts in the file.
///
/// One Cluster can hold several Keyframes, which a Cue Point tells apart by their place in it. It
/// counts from the Cluster's content, a few bytes after the Cluster starts, which is close enough:
/// a Keyframe's bytes are those between two such places.
fn cues_of(point: &CuePoint, segment_start: u64) -> Vec<Cue> {
    point
        .cue_track_positions
        .iter()
        .map(|positions| {
            let place_in_cluster = positions
                .cue_relative_position
                .as_ref()
                .map_or(0, |place| **place);
            Cue {
                track_number: *positions.cue_track,
                time: *point.cue_time,
                position: segment_start
                    .saturating_add(*positions.cue_cluster_position)
                    .saturating_add(place_in_cluster),
            }
        })
        .collect()
}

/// Returns where the Segment's Clusters end: the first element after them, which its `SeekHead`
/// points to, such as the Cues when they follow the frames, else the end of the file, which the
/// Segment runs to. A Keyframe in the last Cluster holds the bytes up to there.
fn clusters_end(segment: &SegmentView, file_end: u64) -> u64 {
    // The Segment holds no Cluster, so no Keyframe reaches any further than the file does
    if segment.first_cluster_position == 0 {
        return file_end;
    }

    segment
        .seek_head
        .iter()
        .flat_map(|seek_head| &seek_head.seek)
        .map(|seek| {
            segment
                .segment_data_position
                .saturating_add(*seek.seek_position)
        })
        .filter(|place| *place > segment.first_cluster_position && *place <= file_end)
        .min()
        .unwrap_or(file_end)
}

/// Returns the Keyframes with the bytes of the video alone, which the bit rates the file states
/// take the other tracks out of, or with every byte between two Keyframes when it states none
/// worth trusting.
fn video_bytes_of(keyframes: &[FileKeyframe], bit_rates: Option<StatedBitRates>) -> Vec<Keyframe> {
    bit_rates
        .and_then(|bit_rates| without_the_other_tracks(keyframes, bit_rates))
        .unwrap_or_else(|| {
            keyframes
                .iter()
                .map(|keyframe| Keyframe {
                    time: keyframe.time,
                    bytes: keyframe.file_bytes,
                })
                .collect()
        })
}

/// Returns the Keyframes with everything but the video taken out of their bytes, at its average
/// bit rate: the file's, which the Cues count, minus the one it states for the video. None when
/// that leaves a Keyframe without bytes of its own.
///
/// The stated bit rates are trusted only when they add up to the file's, as ffmpeg keeps the ones a
/// file states for a track it re-encodes. Reading what the video alone takes up would mean reading
/// the whole file, which an import never does.
fn without_the_other_tracks(
    keyframes: &[FileKeyframe],
    bit_rates: StatedBitRates,
) -> Option<Vec<Keyframe>> {
    let first = keyframes.first()?;
    let played = bit_rates.times_end.checked_sub(first.time)?.as_secs_f64();
    let file_bytes: u64 = keyframes.iter().map(|keyframe| keyframe.file_bytes).sum();
    let file_bit_rate = as_f64(file_bytes) * 8.0 / played;
    if !file_bit_rate.is_normal()
        || (bit_rates.total - file_bit_rate).abs() > file_bit_rate * STATED_BIT_RATES_TOLERANCE
    {
        return None;
    }

    let other_bytes_per_second = (file_bit_rate - bit_rates.video) / 8.0;
    let mut video_keyframes = Vec::with_capacity(keyframes.len());
    for (place, keyframe) in keyframes.iter().enumerate() {
        let ends = keyframes
            .get(place + 1)
            .map_or(bit_rates.times_end, |next| next.time);
        let shows_for = ends.saturating_sub(keyframe.time).as_secs_f64();
        let video_bytes = as_f64(keyframe.file_bytes) - other_bytes_per_second * shows_for;
        // The other tracks can't hold more than the file does: the bit rates say nothing then
        if video_bytes < 1.0 {
            return None;
        }

        video_keyframes.push(Keyframe {
            time: keyframe.time,
            bytes: rounded_bytes(video_bytes),
        });
    }
    Some(video_keyframes)
}

impl StatedBitRates {
    /// Returns what the file states, or None when it leaves out where its times end or the bit
    /// rate of a track that holds frames: nothing can be taken out of a Keyframe's bytes then.
    pub(super) fn of(probe: &Probe, track: &VideoTrack) -> Option<Self> {
        // A Matroska file states how far its times run, which ffprobe gives as its duration, so a
        // file whose times start late, such as one cut out of a recording with `-copyts`, ends
        // there rather than that much further
        let times_end = probe.format.duration()?;

        let mut total = 0.0;
        for stream in probe.streams.iter().filter(|stream| stream.holds_frames()) {
            total += as_f64(stream.bit_rate()?);
        }
        let video = probe
            .streams
            .iter()
            .find(|stream| stream.index == track.stream_index)
            .and_then(super::super::ffprobe::Stream::bit_rate)?;

        Some(Self {
            times_end,
            total,
            video: as_f64(video),
        })
    }
}

/// A file being read element by element, which gives up once it has jumped through it too many
/// times.
///
/// `mkv-element` reaches what follows a file's Clusters by jumping where its `SeekHead` points,
/// and takes the first place it gives after the first Cluster. A file that points one at a later
/// Cluster sends it back there for ever, with no error and no end, so the jumps are counted: such
/// a file fails like any other whose index can't be read.
///
// TODO: drop this reader once `mkv-element` stops going round such a file. In 0.4.0,
// `view::SegmentView::new` reads the Segment's elements in a loop, and on each Cluster it seeks to
// the first `SeekHead` entry past the first Cluster it saw. When that entry points at another
// Cluster, the next turn of the loop reads that Cluster, seeks to the same place again, and never
// ends. Nothing is filed upstream about it.
struct JumpingReader {
    file: File,
    jumps_left: u32,
}

impl Read for JumpingReader {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.file.read(bytes)
    }
}

impl Seek for JumpingReader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.jumps_left = self.jumps_left.checked_sub(1).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "the file sends its reader round its own elements",
            )
        })?;
        self.file.seek(to)
    }

    /// Returns where the file is being read, without counting a jump: `mkv-element` asks for it
    /// once per element it reads, where only a jump can send it round the file.
    fn stream_position(&mut self) -> io::Result<u64> {
        self.file.stream_position()
    }
}

/// Returns the bytes left once the other tracks are out, rounded to whole bytes.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the bytes of a Keyframe are at least 1 and far below 2^53"
)]
fn rounded_bytes(bytes: f64) -> u64 {
    bytes.round() as u64
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use mkv_element::{io::blocking_impl::WriteTo, prelude::Seek as SeekEntry};
    use tempfile::{NamedTempFile, TempDir};

    use super::{super::test_videos, *};
    use crate::domain::library::tracks::{default_video_track, ffprobe, video_tracks};

    /// The bit rates a file states, as ffmpeg writes them when it's told to: the files WatchClub
    /// reads them from are `mkvmerge`'s and `MakeMKV`'s
    const STATED_BIT_RATES: &[&str] = &[
        "-metadata:s:v:0",
        "BPS=100000",
        "-metadata:s:a:0",
        "BPS=65000",
    ];

    /// The ID of the Cues, as a `SeekHead` writes it, marker bits included
    const CUES_ID: u32 = 0x1C53_BB6B;

    /// The bytes a `SeekHead` holds the place of the Cues on, which is room for any place a test
    /// file writes the Cues at
    const SEEK_POSITION_LENGTH: usize = 4;

    /// A Matroska file being written: the elements of its Segment, one after the other, each at a
    /// place its Cues can point to.
    ///
    /// Its `SeekHead` comes first, as a file's does, and says where the Cues start once they're
    /// written: the view reaches what follows the Clusters through it.
    struct SegmentBuilder {
        content: Vec<u8>,
        /// Where the `SeekHead` holds the place of the Cues
        cues_place_at: usize,
    }

    impl SegmentBuilder {
        /// Starts a Segment whose times are in milliseconds, holding these tracks.
        fn with_tracks(track_entry: Vec<TrackEntry>) -> Self {
            let info = Info {
                timestamp_scale: TimestampScale(1_000_000),
                ..Info::default()
            };
            let tracks = Tracks {
                track_entry,
                ..Tracks::default()
            };

            let seek_head = seek_head_to_the_cues(0);
            // The place of the Cues ends the SeekHead, on four bytes, so that filling it in
            // doesn't move what follows
            let cues_place_at = seek_head.len() - SEEK_POSITION_LENGTH;
            let mut content = seek_head;
            content.extend(encoded(&info));
            content.extend(encoded(&tracks));

            Self {
                content,
                cues_place_at,
            }
        }

        /// Adds a Cluster of this many bytes of frames, and returns where it starts in the
        /// Segment's content, which its Keyframes' Cue Points point to.
        fn add_cluster(&mut self, frames: usize) -> u64 {
            let place = u64::try_from(self.content.len()).unwrap();
            self.content.extend(element(Cluster::ID, &vec![0; frames]));
            place
        }

        /// Writes the file: its EBML header, then its Segment, ending with these Cue Points, which
        /// its `SeekHead` then points to. Returns it with where its Cues start in the Segment's
        /// content, which its last Keyframe holds the bytes up to.
        fn write_with_cues(mut self, cue_points: &[Vec<u8>]) -> (NamedTempFile, u64) {
            let cues_at = u32::try_from(self.content.len()).unwrap();
            self.content.extend(element(Cues::ID, &cue_points.concat()));
            self.points_the_seek_head_at(cues_at)
        }

        /// Writes the file with its `SeekHead` pointing at this place in the Segment's content,
        /// and returns it with that place.
        fn points_the_seek_head_at(mut self, place: u32) -> (NamedTempFile, u64) {
            self.content[self.cues_place_at..][..SEEK_POSITION_LENGTH]
                .copy_from_slice(&place.to_be_bytes());

            let mut file = NamedTempFile::new().unwrap();
            file.write_all(&encoded(&Ebml::default())).unwrap();
            file.write_all(&element(Segment::ID, &self.content))
                .unwrap();
            file.flush().unwrap();
            (file, u64::from(place))
        }
    }

    /// A video track of this number, as a file lists it
    fn video_track(number: u64) -> TrackEntry {
        track(number, VIDEO_TRACK_TYPE)
    }

    /// An audio track of this number, which the Cues also list Keyframes of
    fn audio_track(number: u64) -> TrackEntry {
        track(number, 2)
    }

    fn track(number: u64, track_type: u64) -> TrackEntry {
        TrackEntry {
            track_number: TrackNumber(number),
            track_uid: TrackUid(number),
            track_type: TrackType(track_type),
            ..TrackEntry::default()
        }
    }

    /// A Cue Point: a Keyframe of the track at this time, in the Cluster at this place in the
    /// Segment's content
    fn cue(track: u64, time: u64, cluster: u64) -> Vec<u8> {
        encoded(&cue_point(track, time, cluster, None))
    }

    /// The same Cue Point, with the Keyframe's place in its Cluster
    fn cue_in_cluster(track: u64, time: u64, cluster: u64, place_in_cluster: u64) -> Vec<u8> {
        encoded(&cue_point(track, time, cluster, Some(place_in_cluster)))
    }

    /// The same Cue Point, written with its places before its time, as some files do
    fn cue_with_the_time_last(track: u64, time: u64, cluster: u64) -> Vec<u8> {
        let point = cue_point(track, time, cluster, None);
        let mut content = encoded(&point.cue_track_positions[0]);
        content.extend(encoded(&point.cue_time));
        element(CuePoint::ID, &content)
    }

    fn cue_point(track: u64, time: u64, cluster: u64, place_in_cluster: Option<u64>) -> CuePoint {
        CuePoint {
            cue_time: CueTime(time),
            cue_track_positions: vec![CueTrackPositions {
                cue_track: CueTrack(track),
                cue_cluster_position: CueClusterPosition(cluster),
                cue_relative_position: place_in_cluster.map(CueRelativePosition),
                ..CueTrackPositions::default()
            }],
            ..CuePoint::default()
        }
    }

    /// A `SeekHead` saying where the Cues start in the Segment's content
    fn seek_head_to_the_cues(cues_at: u32) -> Vec<u8> {
        let mut seek = element(SeekId::ID, &CUES_ID.to_be_bytes());
        seek.extend(element(SeekPosition::ID, &cues_at.to_be_bytes()));
        element(SeekHead::ID, &element(SeekEntry::ID, &seek))
    }

    /// An element: its ID, how long its content is, and the content.
    fn element(id: VInt64, content: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        Header {
            id,
            size: VInt64::new(u64::try_from(content.len()).unwrap()),
        }
        .write_to(&mut bytes)
        .unwrap();
        bytes.extend(content);
        bytes
    }

    /// An element of a file, as `mkv-element` writes it.
    fn encoded<T: Element>(element: &T) -> Vec<u8> {
        let mut bytes = Vec::new();
        element.write_to(&mut bytes).unwrap();
        bytes
    }

    /// Returns the Keyframes the file's index lists for the video track at this place, of the
    /// video tracks ffprobe counted, with every byte between two of them counted as video.
    fn keyframes(path: &Path, position: usize, count: usize) -> anyhow::Result<Vec<Keyframe>> {
        read_keyframes(path, VideoTrackPlace { position, count }, None)
    }

    /// Returns when each Keyframe shows.
    fn times(keyframes: &[Keyframe]) -> Vec<Duration> {
        keyframes.iter().map(|keyframe| keyframe.time).collect()
    }

    /// Returns a Keyframe at this second, holding these bytes.
    fn keyframe(seconds: f64, bytes: u64) -> Keyframe {
        Keyframe {
            time: Duration::from_secs_f64(seconds),
            bytes,
        }
    }

    /// Returns a Keyframe as the Cues give it, at this second, with these bytes of the file.
    fn file_keyframe(seconds: f64, file_bytes: u64) -> FileKeyframe {
        FileKeyframe {
            time: Duration::from_secs_f64(seconds),
            file_bytes,
        }
    }

    #[test]
    fn reads_when_each_keyframe_of_the_video_shows() {
        let folder = TempDir::new().unwrap();
        let path = test_videos::write(folder.path(), "video.mkv", 4, &[]);

        let keyframes = keyframes(&path, 0, 1).unwrap();

        // The Cues say what the frames do: when each Keyframe shows
        let (keyframe_times, _) = test_videos::packets(&path);
        assert_eq!(times(&keyframes), keyframe_times);
    }

    #[test]
    fn reads_a_file_whose_cues_come_before_its_clusters() {
        let folder = TempDir::new().unwrap();
        let path = test_videos::write(folder.path(), "cues_first.mkv", 4, &["-cues_to_front", "1"]);

        let keyframes = keyframes(&path, 0, 1).unwrap();

        let (keyframe_times, _) = test_videos::packets(&path);
        assert_eq!(times(&keyframes), keyframe_times);
    }

    #[test]
    fn reads_a_file_holding_a_cover_picture() {
        let folder = TempDir::new().unwrap();
        let cover = test_videos::write_picture(folder.path(), "cover.jpg");
        let path = test_videos::write(
            folder.path(),
            "with_cover.mkv",
            4,
            &[
                "-attach",
                cover.to_str().unwrap(),
                "-metadata:s:t",
                "mimetype=image/jpeg",
            ],
        );

        // The picture is an attachment, which the view loads into memory and no track holds
        let keyframes = keyframes(&path, 0, 1).unwrap();

        let (keyframe_times, _) = test_videos::packets(&path);
        assert_eq!(times(&keyframes), keyframe_times);
    }

    #[test]
    fn gives_each_keyframe_of_a_cluster_its_own_bytes() {
        let mut segment = SegmentBuilder::with_tracks(vec![video_track(1)]);
        let cluster = segment.add_cluster(200);
        // Two Keyframes of one Cluster, which only their places in it tell apart
        let cue_points = [
            cue_in_cluster(1, 0, cluster, 10),
            cue_in_cluster(1, 10, cluster, 60),
        ];
        let (file, cues_at) = segment.write_with_cues(&cue_points);

        let keyframes = keyframes(file.path(), 0, 1).unwrap();

        assert_eq!(keyframes[0].time, Duration::from_millis(0));
        assert_eq!(keyframes[1].time, Duration::from_millis(10));
        assert_eq!(keyframes[0].bytes, 50);
        // The Clusters end where the Cues start, which the last Keyframe holds the bytes up to
        assert_eq!(keyframes[1].bytes, cues_at - (cluster + 60));
    }

    #[test]
    fn reads_a_cue_point_whose_time_comes_after_its_places() {
        let mut segment = SegmentBuilder::with_tracks(vec![video_track(1)]);
        let cluster = segment.add_cluster(200);
        let cue_points = [
            cue_with_the_time_last(1, 0, cluster),
            cue_with_the_time_last(1, 10, cluster + 100),
        ];
        let (file, _) = segment.write_with_cues(&cue_points);

        let keyframes = keyframes(file.path(), 0, 1).unwrap();

        assert_eq!(
            times(&keyframes),
            [Duration::ZERO, Duration::from_millis(10)]
        );
    }

    #[test]
    fn reads_the_keyframes_of_the_video_track_asked_for() {
        let tracks = vec![audio_track(1), video_track(2), video_track(3)];
        let mut segment = SegmentBuilder::with_tracks(tracks);
        let cluster = segment.add_cluster(200);
        let cue_points = [
            cue(2, 0, cluster),
            cue(3, 5, cluster + 50),
            cue(2, 10, cluster + 100),
            cue(1, 0, cluster),
        ];
        let (file, _) = segment.write_with_cues(&cue_points);

        let first = keyframes(file.path(), 0, 2).unwrap();
        let second = keyframes(file.path(), 1, 2).unwrap();

        assert_eq!(times(&first), [Duration::ZERO, Duration::from_millis(10)]);
        assert_eq!(times(&second), [Duration::from_millis(5)]);
    }

    #[test]
    fn fails_for_a_file_being_recorded() {
        // A file written as it is recorded says how long neither its Segment nor its Clusters are,
        // and indexes nothing
        let folder = TempDir::new().unwrap();
        let path = test_videos::write_to_a_pipe(folder.path(), "recorded.mkv", 2);

        assert!(keyframes(&path, 0, 1).is_err());
    }

    #[test]
    fn fails_for_a_file_that_sends_its_reader_round_its_own_clusters() {
        // A file whose SeekHead points at a Cluster rather than at what follows them: a reader
        // that jumps there finds a Cluster again, and would go round for ever
        let mut segment = SegmentBuilder::with_tracks(vec![video_track(1)]);
        segment.add_cluster(200);
        let second_cluster = u32::try_from(segment.add_cluster(200)).unwrap();
        let (file, _) = segment.points_the_seek_head_at(second_cluster);

        assert!(keyframes(file.path(), 0, 1).is_err());
    }

    #[test]
    fn fails_when_the_file_lists_video_tracks_ffprobe_left_out() {
        let tracks = vec![video_track(1), video_track(2)];
        let mut segment = SegmentBuilder::with_tracks(tracks);
        let cluster = segment.add_cluster(200);
        let (file, _) = segment.write_with_cues(&[cue(2, 0, cluster)]);

        // ffprobe gave one stream for the file's two video tracks, so no place names a track
        assert!(keyframes(file.path(), 0, 1).is_err());
    }

    #[test]
    fn fails_for_a_file_without_an_index_of_its_video() {
        let mut without_cues = SegmentBuilder::with_tracks(vec![video_track(1)]);
        without_cues.add_cluster(200);
        let (without_cues, _) = without_cues.write_with_cues(&[]);
        let mut of_another_track = SegmentBuilder::with_tracks(vec![video_track(1)]);
        let cluster = of_another_track.add_cluster(200);
        let (of_another_track, _) = of_another_track.write_with_cues(&[cue(9, 0, cluster)]);

        assert!(keyframes(without_cues.path(), 0, 1).is_err());
        assert!(keyframes(of_another_track.path(), 0, 1).is_err());
    }

    #[test]
    fn states_the_bit_rates_only_when_every_track_that_holds_frames_has_one() {
        // A file cut out of a recording, whose times start at 8.8 seconds and run to 20
        let probe: Probe = serde_json::from_value(serde_json::json!({
            "format": {"format_name": "matroska,webm", "start_time": "8.823000",
                       "duration": "20.023000"},
            "streams": [
                {"index": 0, "codec_type": "video", "codec_name": "hevc", "width": 1920,
                 "height": 1080, "tags": {"BPS-eng": "4000000"}},
                {"index": 1, "codec_type": "audio", "codec_name": "eac3",
                 "tags": {"BPS": "640000"}},
                // An attachment, such as a font, holds no frames
                {"index": 2, "codec_type": "attachment", "codec_name": "ttf"},
            ],
        }))
        .unwrap();
        let video_tracks = video_tracks(&probe);
        let track = default_video_track(&video_tracks).unwrap();

        let rates = StatedBitRates::of(&probe, track).unwrap();

        // The duration of a Matroska file is where its times end, not how long it plays
        assert_eq!(rates.times_end, Duration::from_secs_f64(20.023));
        assert_eq!(rates.total, 4_640_000.0);
        assert_eq!(rates.video, 4_000_000.0);
    }

    #[test]
    fn states_no_bit_rates_when_a_track_leaves_its_own_out() {
        let probe: Probe = serde_json::from_value(serde_json::json!({
            "format": {"format_name": "matroska,webm", "start_time": "0.000000",
                       "duration": "60.000000"},
            "streams": [
                {"index": 0, "codec_type": "video", "codec_name": "hevc", "width": 1920,
                 "height": 1080, "tags": {"BPS-eng": "4000000"}},
                {"index": 1, "codec_type": "audio", "codec_name": "eac3"},
            ],
        }))
        .unwrap();
        let video_tracks = video_tracks(&probe);
        let track = default_video_track(&video_tracks).unwrap();

        assert_eq!(StatedBitRates::of(&probe, track), None);
    }

    #[tokio::test]
    async fn ends_the_times_of_a_file_cut_out_of_a_recording_at_its_last_frame() {
        let folder = TempDir::new().unwrap();
        let whole = test_videos::write(folder.path(), "whole.mkv", 10, STATED_BIT_RATES);
        // A copy of its second half that keeps its times, as one cut out of a recording does:
        // they start where the cut did, and end where the whole file's end
        let cut = folder.path().join("cut.mkv");
        test_videos::copy_from_keeping_the_times(&whole, &cut, "5");
        let probe = ffprobe::probe(&cut).await.unwrap();
        let video_tracks = video_tracks(&probe);
        let track = default_video_track(&video_tracks).unwrap();

        let rates = StatedBitRates::of(&probe, track).unwrap();

        // Its times end at its last frame, rather than its duration after they start: that
        // duration is already their end
        let starts_at = probe.format.start_time().unwrap();
        let duration = probe.format.duration().unwrap();
        assert!(starts_at > Duration::from_secs(3), "{starts_at:?}");
        let (keyframe_times, _) = test_videos::packets(&cut);
        let last_keyframe = *keyframe_times.last().unwrap();
        assert!(rates.times_end > last_keyframe, "{:?}", rates.times_end);
        assert!(rates.times_end < starts_at + duration);
    }

    #[test]
    fn takes_the_other_tracks_out_of_each_keyframes_bytes() {
        // 10 seconds of a file at 800 kbit/s, whose video is 640 kbit/s: a tenth of a second of
        // the rest takes 2000 bytes
        let keyframes = [file_keyframe(0.0, 500_000), file_keyframe(5.0, 500_000)];
        let bit_rates = StatedBitRates {
            times_end: Duration::from_secs(10),
            total: 800_000.0,
            video: 640_000.0,
        };

        let video = video_bytes_of(&keyframes, Some(bit_rates));

        assert_eq!(video, [keyframe(0.0, 400_000), keyframe(5.0, 400_000)]);
    }

    #[test]
    fn counts_every_byte_as_video_when_the_stated_bit_rates_say_otherwise() {
        let keyframes = [file_keyframe(0.0, 500_000), file_keyframe(5.0, 500_000)];
        // A file that states far less than its 800 kbit/s, such as one whose audio was re-encoded
        let stale = StatedBitRates {
            times_end: Duration::from_secs(10),
            total: 500_000.0,
            video: 400_000.0,
        };

        let video = video_bytes_of(&keyframes, Some(stale));

        assert_eq!(video, [keyframe(0.0, 500_000), keyframe(5.0, 500_000)]);
    }

    #[test]
    fn counts_every_byte_as_video_when_a_keyframe_would_hold_none() {
        // A stretch with no video in it: its bytes are the other tracks' alone
        let keyframes = [file_keyframe(0.0, 999_000), file_keyframe(5.0, 1_000)];
        let bit_rates = StatedBitRates {
            times_end: Duration::from_secs(10),
            total: 800_000.0,
            video: 640_000.0,
        };

        let video = video_bytes_of(&keyframes, Some(bit_rates));

        assert_eq!(video, [keyframe(0.0, 999_000), keyframe(5.0, 1_000)]);
    }

    #[test]
    fn counts_every_byte_as_video_without_stated_bit_rates() {
        let keyframes = [file_keyframe(0.0, 500_000), file_keyframe(5.0, 500_000)];

        let video = video_bytes_of(&keyframes, None);

        assert_eq!(video, [keyframe(0.0, 500_000), keyframe(5.0, 500_000)]);
    }
}
