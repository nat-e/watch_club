//! The Matroska index: the Cues that a Matroska or `WebM` file writes so that players can seek in
//! it. They say when each Keyframe of a track shows and where it sits in the file, so reading them
//! gives a video's Keyframes in a moment, without reading the video itself.
//!
//! A file holds one Segment, whose elements say what the others are: its Info, its Tracks, its Cues,
//! and the Clusters, where the frames sit. Its `SeekHead`s list where the elements are, often behind
//! the Clusters, and can list each other. `SegmentWalk` follows them to the three elements WatchClub
//! needs, which it finds in a few reads. It decodes nothing of the others, as `ebml` says why.
//!
//! The Cues give places in the file, where the frames of every track sit together, so a Keyframe's
//! bytes hold the other tracks too. The bit rates the file states take them out, when they're
//! worth trusting.

use std::{
    collections::{BTreeSet, HashSet, VecDeque},
    path::Path,
    time::Duration,
};

use anyhow::Context;

use super::{
    Keyframe, Probe, VideoTrack, VideoTrackPlace, as_f64,
    ebml::{Children, Content, Element, ElementId},
    file::FileReader,
};

/// The elements this module reads, by their names in the Matroska specification
mod id {
    use super::ElementId;

    pub(super) const SEGMENT: ElementId = 0x1853_8067;

    pub(super) const SEEK_HEAD: ElementId = 0x114D_9B74;
    pub(super) const SEEK: ElementId = 0x4DBB;
    pub(super) const SEEK_ID: ElementId = 0x53AB;
    pub(super) const SEEK_POSITION: ElementId = 0x53AC;

    pub(super) const INFO: ElementId = 0x1549_A966;
    pub(super) const TIMESTAMP_SCALE: ElementId = 0x2A_D7B1;

    pub(super) const TRACKS: ElementId = 0x1654_AE6B;
    pub(super) const TRACK_ENTRY: ElementId = 0xAE;
    pub(super) const TRACK_NUMBER: ElementId = 0xD7;
    pub(super) const TRACK_TYPE: ElementId = 0x83;

    pub(super) const CLUSTER: ElementId = 0x1F43_B675;

    pub(super) const CUES: ElementId = 0x1C53_BB6B;
    pub(super) const CUE_POINT: ElementId = 0xBB;
    pub(super) const CUE_TIME: ElementId = 0xB3;
    pub(super) const CUE_TRACK_POSITIONS: ElementId = 0xB7;
    pub(super) const CUE_TRACK: ElementId = 0xF7;
    pub(super) const CUE_CLUSTER_POSITION: ElementId = 0xF1;
    pub(super) const CUE_RELATIVE_POSITION: ElementId = 0xF0;
}

/// The elements of a file that looking for its index may read. A file holds a few before its
/// Clusters, so one that needs more is damaged, or made to keep its reader busy
const MAX_ELEMENTS: usize = 1_000;

/// The nanoseconds one unit of a file's times lasts, unless its Info says otherwise
const DEFAULT_TIMESTAMP_SCALE: u64 = 1_000_000;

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
    let file = FileReader::open(path)?;
    let keyframes = Index::read(&file)?.keyframes(video_track)?;
    Ok(video_bytes_of(&keyframes, bit_rates))
}

/// What the file says of its Keyframes.
struct Index {
    /// The nanoseconds one unit of its times lasts
    timestamp_scale: u64,
    /// The number of each of its video tracks, in the order it lists them
    video_track_numbers: Vec<u64>,
    cues: Vec<Cue>,
    /// Where its other elements than Clusters start in the file, as far as they're known: the
    /// frames of a Cluster stop at the next one
    non_cluster_positions: BTreeSet<u64>,
    /// Where the Segment ends, which its last Cluster can run to
    segment_end: u64,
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
    /// Reads the index of the file's Segment. It fails when the file holds no Segment, or one without
    /// its Info, Tracks or Cues, when one of them is damaged, and when its times have no scale.
    fn read(file: &FileReader) -> anyhow::Result<Self> {
        let walk = SegmentWalk::run(file)?;
        let info = walk.info.context("the file holds no Matroska Info")?;
        let tracks = walk.tracks.context("the file holds no Matroska Tracks")?;
        let cues = walk.cues.context("the file holds no Matroska Cues")?;

        let timestamp_scale = info
            .children()?
            .number(id::TIMESTAMP_SCALE)?
            .unwrap_or(DEFAULT_TIMESTAMP_SCALE);
        // Every Keyframe would show at 0
        anyhow::ensure!(timestamp_scale > 0, "the file says no scale for its times");

        Ok(Self {
            timestamp_scale,
            video_track_numbers: video_track_numbers(&tracks.children()?)?,
            cues: list_cues(&cues.children()?, walk.segment_start)?,
            non_cluster_positions: walk.non_cluster_positions,
            segment_end: walk.segment_end,
        })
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
                let next_position = cues.get(place + 1).map_or_else(
                    || self.end_of_cluster_at(cue.position),
                    |next| next.position,
                );
                FileKeyframe {
                    time: Duration::from_nanos(cue.time.saturating_mul(self.timestamp_scale)),
                    file_bytes: next_position.saturating_sub(cue.position),
                }
            })
            .collect();
        Ok(keyframes)
    }

    /// Returns where the last Cluster, which holds the frame at this place, ends: at the next
    /// element that isn't a Cluster, such as the Cues, else at the end of the Segment.
    fn end_of_cluster_at(&self, position: u64) -> u64 {
        self.non_cluster_positions
            .range(position..)
            .next()
            .copied()
            .unwrap_or(self.segment_end)
    }
}

/// A walk through a file's Segment, from one element to the next, which gathers those that make its
/// index. It never goes through the Clusters, which are nearly all of the file.
struct SegmentWalk {
    /// Where the Segment's content starts in the file, which the places it writes count from
    segment_start: u64,
    /// Where it ends, or where the file does when it's sooner or when the Segment doesn't say
    segment_end: u64,
    info: Option<Content>,
    tracks: Option<Content>,
    cues: Option<Content>,
    /// Where the elements it found that aren't Clusters start
    non_cluster_positions: BTreeSet<u64>,
}

/// A place in the file where an element should start.
struct Place {
    position: u64,
    /// What the `SeekHead` that lists the place says is there, or None for the place where the
    /// element before it ends
    expected_id: Option<ElementId>,
}

impl Place {
    /// Returns the element that starts there, or None when none does, or another than expected.
    ///
    /// A wrong place is often among the frames of a Cluster, and almost any bytes decode as an
    /// element's header: only its ID tells it's a wrong one.
    fn find_element(&self, file: &FileReader) -> anyhow::Result<Option<Element>> {
        let element = Element::at(file, self.position)?;
        Ok(element.filter(|element| self.expected_id.is_none_or(|id| id == element.id)))
    }
}

impl SegmentWalk {
    /// Walks from the Segment's start, then from each place that a `SeekHead` lists, until it has the
    /// three elements of the index. It leaves a stretch at a Cluster, which thousands of others can
    /// follow, or at an element it already visited. It then only checks the places left, which say
    /// where the Clusters end.
    ///
    /// The `SeekHead`s of a damaged or edited file can list wrong places, which it ignores. It fails
    /// when the file holds no Segment, and when the file can't be read.
    fn run(file: &FileReader) -> anyhow::Result<Self> {
        let segment = find_segment(file)?;
        let mut walk = Self {
            segment_start: segment.content_position,
            segment_end: segment
                .end()
                .filter(|end| *end <= file.size)
                .unwrap_or(file.size),
            info: None,
            tracks: None,
            cues: None,
            non_cluster_positions: BTreeSet::new(),
        };

        let mut visited_positions = HashSet::new();
        let mut places = VecDeque::from([Place {
            position: walk.segment_start,
            expected_id: None,
        }]);
        for _ in 0..MAX_ELEMENTS {
            let Some(place) = places.pop_front() else {
                break;
            };
            if place.position >= walk.segment_end {
                continue;
            }
            let Some(element) = place.find_element(file)? else {
                continue;
            };
            if !visited_positions.insert(place.position) || element.id == id::CLUSTER {
                continue;
            }

            walk.non_cluster_positions.insert(place.position);
            if walk.has_index() {
                continue;
            }

            if element.id == id::SEEK_HEAD {
                places.extend(walk.read_seek_head(file, &element)?);
            } else {
                walk.keep_if_in_index(file, &element)?;
            }
            // The rest of the stretch comes before the places listed
            if let Some(position) = element.end() {
                places.push_front(Place {
                    position,
                    expected_id: None,
                });
            }
        }
        Ok(walk)
    }

    /// Returns whether it found the three elements of the index.
    const fn has_index(&self) -> bool {
        self.info.is_some() && self.tracks.is_some() && self.cues.is_some()
    }

    /// Returns the places that the `SeekHead` lists, but for the Clusters': some files list every
    /// one.
    fn read_seek_head(&self, file: &FileReader, element: &Element) -> anyhow::Result<Vec<Place>> {
        let Some(content) = element.read_content(file)? else {
            return Ok(Vec::new());
        };

        let mut places = Vec::new();
        for seek in content.children()?.all(id::SEEK) {
            let seek = seek?;
            let listed_id = seek
                .number(id::SEEK_ID)?
                .and_then(|id| ElementId::try_from(id).ok());
            let (Some(listed_id), Some(position)) = (listed_id, seek.number(id::SEEK_POSITION)?)
            else {
                continue;
            };
            if listed_id != id::CLUSTER {
                places.push(Place {
                    position: self.segment_start.saturating_add(position),
                    expected_id: Some(listed_id),
                });
            }
        }
        Ok(places)
    }

    /// Keeps what the element holds when it's the first Info, Tracks or Cues of the Segment.
    fn keep_if_in_index(&mut self, file: &FileReader, element: &Element) -> anyhow::Result<()> {
        let kept = match element.id {
            id::INFO => &mut self.info,
            id::TRACKS => &mut self.tracks,
            id::CUES => &mut self.cues,
            _ => return Ok(()),
        };
        if kept.is_none() {
            *kept = element.read_content(file)?;
        }
        Ok(())
    }
}

/// Returns the file's Segment, which follows its EBML header. The rare files that link several hold
/// the video that ffprobe read in the first.
fn find_segment(file: &FileReader) -> anyhow::Result<Element> {
    let mut position = 0;
    for _ in 0..MAX_ELEMENTS {
        let Some(element) = Element::at(file, position)? else {
            break;
        };
        if element.id == id::SEGMENT {
            return Ok(element);
        }
        let Some(end) = element.end() else {
            break;
        };
        position = end;
    }
    anyhow::bail!("the file holds no Matroska Segment")
}

/// Returns the number of each video track that the Tracks list, in their order.
fn video_track_numbers(tracks: &Children) -> anyhow::Result<Vec<u64>> {
    let mut numbers = Vec::new();
    for track in tracks.all(id::TRACK_ENTRY) {
        let track = track?;
        if track.number(id::TRACK_TYPE)? == Some(VIDEO_TRACK_TYPE) {
            numbers.push(track.number(id::TRACK_NUMBER)?.unwrap_or_default());
        }
    }
    Ok(numbers)
}

/// Returns what the Cues say of each track's Keyframes.
///
/// One Cluster can hold several Keyframes, which a Cue Point tells apart by their place in it. It
/// counts from the Cluster's content, a few bytes after the Cluster starts, which is close enough:
/// a Keyframe's bytes are those between two such places.
fn list_cues(cue_points: &Children, segment_start: u64) -> anyhow::Result<Vec<Cue>> {
    let mut cues = Vec::new();
    for point in cue_points.all(id::CUE_POINT) {
        let point = point?;
        let time = point.number(id::CUE_TIME)?.unwrap_or_default();

        for positions in point.all(id::CUE_TRACK_POSITIONS) {
            let positions = positions?;
            let number = |id| positions.number(id).map(Option::unwrap_or_default);
            cues.push(Cue {
                track_number: number(id::CUE_TRACK)?,
                time,
                position: segment_start
                    .saturating_add(number(id::CUE_CLUSTER_POSITION)?)
                    .saturating_add(number(id::CUE_RELATIVE_POSITION)?),
            });
        }
    }
    Ok(cues)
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
/// the whole file, which an import only does without an index.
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
    use std::{io::Write, time::Duration};

    // Both named, as `super` has its own
    use mkv_element::prelude::Element;
    use mkv_element::{io::blocking_impl::WriteTo, prelude::*};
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

    /// The ID of the Tags, which the reader has no need of
    const TAGS_ID: ElementId = 0x1254_C367;

    /// A Void, the element that fills the room left between others, holding nothing
    const EMPTY_VOID: [u8; 2] = [0xEC, 0x80];

    /// A length that says it isn't known, on 1 byte
    const UNKNOWN_LENGTH: &[u8] = &[0xFF];

    /// The same, on 8 bytes, as ffmpeg writes it
    const LONG_UNKNOWN_LENGTH: &[u8] = &[0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF];

    /// A Matroska file being written: the elements of its Segment, one after the other, each at a
    /// place its Cues can point to.
    ///
    /// Its `SeekHead` comes first, as a file's does, and says where one element that follows the
    /// Clusters starts once it's written.
    struct SegmentBuilder {
        content: Vec<u8>,
    }

    impl SegmentBuilder {
        /// Starts a Segment whose times are in milliseconds, holding these tracks.
        fn with_tracks(track_entry: Vec<TrackEntry>) -> Self {
            let info = encoded(&Info {
                timestamp_scale: TimestampScale(1_000_000),
                ..Info::default()
            });
            let tracks = encoded(&Tracks {
                track_entry,
                ..Tracks::default()
            });
            Self::with_elements(&[info, tracks])
        }

        /// Starts a Segment holding these elements after its `SeekHead`.
        fn with_elements(elements: &[Vec<u8>]) -> Self {
            // Takes the room of the one that `write_listing` puts in its place
            let mut content = seek_head(&[(id::CUES, 0)]);
            content.extend(elements.concat());
            Self { content }
        }

        /// Adds an element, and returns where it starts in the Segment's content.
        fn add(&mut self, element: &[u8]) -> u64 {
            let place = u64::try_from(self.content.len()).unwrap();
            self.content.extend(element);
            place
        }

        /// Adds a Cluster of this many bytes of frames, and returns where it starts in the
        /// Segment's content, which its Keyframes' Cue Points point to.
        ///
        /// Its frames decode as empty elements, as those of a real file decode as some element or
        /// other.
        fn add_cluster(&mut self, frames: usize) -> u64 {
            let content: Vec<u8> = EMPTY_VOID.iter().copied().cycle().take(frames).collect();
            self.add(&element(Cluster::ID, &content))
        }

        /// Adds the Cues, with these Cue Points, and returns where they start.
        fn add_cues(&mut self, cue_points: &[Vec<u8>]) -> u64 {
            self.add(&element(Cues::ID, &cue_points.concat()))
        }

        /// Writes the file: its EBML header, then its Segment, ending with these Cue Points, which
        /// its `SeekHead` then points to. Returns it with where its Cues start in the Segment's
        /// content, which its last Keyframe holds the bytes up to.
        fn write_with_cues(mut self, cue_points: &[Vec<u8>]) -> (NamedTempFile, u64) {
            let cues_at = self.add_cues(cue_points);
            (self.write_listing(id::CUES, cues_at), cues_at)
        }

        /// Writes the file with its first `SeekHead` listing this element at this place in the
        /// Segment's content.
        fn write_listing(self, id: ElementId, place: u64) -> NamedTempFile {
            let length = VInt64::new(u64::try_from(self.content.len()).unwrap());
            self.write_listing_with_length(id, place, &encoded_length(length))
        }

        /// Writes the same file, whose Segment says this of its length.
        fn write_listing_with_length(
            mut self,
            id: ElementId,
            place: u64,
            length: &[u8],
        ) -> NamedTempFile {
            let seek_head = seek_head(&[(id, place)]);
            self.content[..seek_head.len()].copy_from_slice(&seek_head);

            let mut file = NamedTempFile::new().unwrap();
            file.write_all(&encoded(&Ebml::default())).unwrap();
            file.write_all(&id::SEGMENT.to_be_bytes()).unwrap();
            file.write_all(length).unwrap();
            file.write_all(&self.content).unwrap();
            file.flush().unwrap();
            file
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

    /// A `SeekHead` listing these elements: what each one is, and where it starts in the Segment's
    /// content
    fn seek_head(listed: &[(ElementId, u64)]) -> Vec<u8> {
        let seeks: Vec<u8> = listed
            .iter()
            .flat_map(|(id, place)| {
                let place = u32::try_from(*place).unwrap();
                let mut seek = element(SeekId::ID, &id.to_be_bytes());
                seek.extend(element(SeekPosition::ID, &place.to_be_bytes()));
                element(Seek::ID, &seek)
            })
            .collect();
        element(SeekHead::ID, &seeks)
    }

    /// A tag that leaves out what it's about, which the Matroska rules ask for
    fn tags_without_targets() -> Vec<u8> {
        let name = element(TagName::ID, b"TITLE");
        element(Tags::ID, &element(Tag::ID, &element(SimpleTag::ID, &name)))
    }

    /// The length of an element, as its header writes it.
    fn encoded_length(length: VInt64) -> Vec<u8> {
        let mut bytes = Vec::new();
        length.write_to(&mut bytes).unwrap();
        bytes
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

        // The picture is an attachment, which no track holds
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
    fn follows_seek_heads_that_list_each_other_to_the_cues() {
        for seek_heads_between in [0, 1] {
            let mut segment = SegmentBuilder::with_tracks(vec![video_track(1)]);
            let cluster = segment.add_cluster(200);
            let cues = segment.add_cues(&[cue(1, 0, cluster)]);
            // Another Cluster, so that nothing leads to the Cues but the SeekHeads
            segment.add_cluster(200);
            let mut listed = segment.add(&seek_head(&[(id::CUES, cues)]));
            for _ in 0..seek_heads_between {
                segment.add_cluster(200);
                listed = segment.add(&seek_head(&[(id::SEEK_HEAD, listed)]));
            }
            let file = segment.write_listing(id::SEEK_HEAD, listed);

            let keyframes = keyframes(file.path(), 0, 1).unwrap();

            assert_eq!(keyframes, [keyframe(0.0, cues - cluster)]);
        }
    }

    #[test]
    fn finds_the_cues_that_follow_a_listed_element() {
        let mut segment = SegmentBuilder::with_tracks(vec![video_track(1)]);
        let cluster = segment.add_cluster(200);
        let tags = segment.add(&tags_without_targets());
        segment.add_cues(&[cue(1, 0, cluster)]);
        let file = segment.write_listing(TAGS_ID, tags);

        let keyframes = keyframes(file.path(), 0, 1).unwrap();

        // The Clusters end at the tags, which come first
        assert_eq!(keyframes, [keyframe(0.0, tags - cluster)]);
    }

    #[test]
    fn ignores_the_broken_elements_it_doesnt_need() {
        // A track that states its DefaultDuration twice, and a tag without its Targets
        let mut track = encoded(&TrackNumber(1));
        track.extend(encoded(&TrackType(VIDEO_TRACK_TYPE)));
        track.extend(encoded(&DefaultDuration(40_000_000)).repeat(2));
        let tracks = element(Tracks::ID, &element(TrackEntry::ID, &track));
        let mut segment = SegmentBuilder::with_elements(&[encoded(&Info::default()), tracks]);
        segment.add(&tags_without_targets());
        let cluster = segment.add_cluster(200);
        let (file, _) = segment.write_with_cues(&[cue(1, 0, cluster)]);

        let keyframes = keyframes(file.path(), 0, 1).unwrap();

        assert_eq!(times(&keyframes), [Duration::ZERO]);
    }

    #[test]
    fn reads_a_segment_of_unknown_length_or_longer_than_the_file() {
        let longer_than_the_file = encoded_length(VInt64::new(1_000_000));
        for length in [UNKNOWN_LENGTH, LONG_UNKNOWN_LENGTH, &longer_than_the_file] {
            let mut segment = SegmentBuilder::with_tracks(vec![video_track(1)]);
            let cluster = segment.add_cluster(200);
            let cues = segment.add_cues(&[cue(1, 0, cluster)]);
            let file = segment.write_listing_with_length(id::CUES, cues, length);

            let keyframes = keyframes(file.path(), 0, 1).unwrap();

            assert_eq!(keyframes, [keyframe(0.0, cues - cluster)]);
        }
    }

    #[test]
    fn gives_the_last_keyframe_its_bytes_when_a_seek_head_lists_the_clusters() {
        let mut segment = SegmentBuilder::with_tracks(vec![video_track(1)]);
        let clusters = [(); 3].map(|()| segment.add_cluster(200));
        let seek_head = segment.add(&seek_head(&clusters.map(|place| (id::CLUSTER, place))));
        segment.add_cues(&[cue(1, 0, clusters[0]), cue(1, 10, clusters[1])]);
        let file = segment.write_listing(id::SEEK_HEAD, seek_head);

        let keyframes = keyframes(file.path(), 0, 1).unwrap();

        // The last one holds the third Cluster too, which starts with no Keyframe
        assert_eq!(keyframes[1].bytes, seek_head - clusters[1]);
    }

    #[test]
    fn ignores_the_wrong_places_a_seek_head_lists() {
        // Before the place of the Cues, then after it, when the index is already found
        for cues_come_first in [false, true] {
            let mut segment = SegmentBuilder::with_tracks(vec![video_track(1)]);
            // Longer than the elements that looking for the index may read
            let frames = 3 * MAX_ELEMENTS;
            let cluster = segment.add_cluster(frames);
            let first_frame = u64::try_from(segment.content.len() - frames).unwrap();
            let cues = segment.add_cues(&[cue(1, 0, cluster)]);
            segment.add_cluster(200);
            let seek_head_place = u64::try_from(segment.content.len()).unwrap();
            let mut listed = vec![
                (id::SEEK_HEAD, seek_head_place),
                // Among the frames of the Cluster, at the Cluster and the Cues, and past the end of
                // the file
                (TAGS_ID, first_frame + 50),
                (TAGS_ID, cluster),
                (TAGS_ID, cues),
                (TAGS_ID, 1_000_000),
            ];
            let cues_at = if cues_come_first { 0 } else { listed.len() };
            listed.insert(cues_at, (id::CUES, cues));
            let seek_head = segment.add(&seek_head(&listed));
            let file = segment.write_listing(id::SEEK_HEAD, seek_head);

            let keyframes = keyframes(file.path(), 0, 1).unwrap();

            assert_eq!(keyframes, [keyframe(0.0, cues - cluster)]);
        }
    }

    #[test]
    fn ends_the_last_cluster_with_its_segment() {
        // The Cues come first, so nothing follows the Cluster in its Segment
        let mut segment = SegmentBuilder::with_tracks(vec![video_track(1)]);
        let cues = u64::try_from(segment.content.len()).unwrap();
        // The Cues take as many bytes whichever of the two places they hold
        let cues_length = u64::try_from(element(Cues::ID, &cue(1, 0, cues)).len()).unwrap();
        segment.add_cues(&[cue(1, 0, cues + cues_length)]);
        let cluster = segment.add_cluster(200);
        assert_eq!(cluster, cues + cues_length);
        let segment_end = u64::try_from(segment.content.len()).unwrap();
        let mut file = segment.write_listing(id::CUES, cues);
        // Such as a second Segment
        file.write_all(&[1; 500]).unwrap();
        file.flush().unwrap();

        let keyframes = keyframes(file.path(), 0, 1).unwrap();

        assert_eq!(keyframes, [keyframe(0.0, segment_end - cluster)]);
    }

    #[test]
    fn fails_for_a_file_whose_times_have_no_scale() {
        let info = element(Info::ID, &element(TimestampScale::ID, &[0]));
        let tracks = encoded(&Tracks {
            track_entry: vec![video_track(1)],
            ..Tracks::default()
        });
        let mut segment = SegmentBuilder::with_elements(&[info, tracks]);
        let cluster = segment.add_cluster(200);
        let (file, _) = segment.write_with_cues(&[cue(1, 0, cluster)]);

        assert!(keyframes(file.path(), 0, 1).is_err());
    }

    #[test]
    fn fails_for_a_file_whose_seek_head_only_leads_to_clusters() {
        let mut segment = SegmentBuilder::with_tracks(vec![video_track(1)]);
        segment.add_cluster(200);
        let second_cluster = segment.add_cluster(200);
        let file = segment.write_listing(id::CUES, second_cluster);

        assert!(keyframes(file.path(), 0, 1).is_err());
    }

    #[test]
    fn fails_for_a_file_whose_cues_are_damaged() {
        let mut segment = SegmentBuilder::with_tracks(vec![video_track(1)]);
        let cluster = segment.add_cluster(200);
        // Cues whose second half is zeros, which would leave out the end of the video
        let cues = segment.add(&element(
            Cues::ID,
            &[cue(1, 0, cluster), vec![0; 20]].concat(),
        ));
        let file = segment.write_listing(id::CUES, cues);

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
