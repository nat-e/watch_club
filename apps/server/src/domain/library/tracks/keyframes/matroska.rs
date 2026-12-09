//! The Matroska index: the Cues that a Matroska or `WebM` file writes so that players can seek in
//! it. They say when each Keyframe of a track shows and where it sits in the file, so reading them
//! gives a video's Keyframes in a moment, without reading the video itself.
//!
//! A Matroska file is a tree of EBML elements, each written as its ID, its length and its content.
//! This module walks that tree down to the few elements that say where the Keyframes are, and
//! seeks over the rest, the video's own data above all. The Segment's `SeekHead` says where its
//! Info, Tracks and Cues sit, so they're read without touching the Clusters its frames fill. A
//! file written as it was recorded has no index, and gives none.
//!
//! The Cues give places in the file, where the frames of every track sit together, so a Keyframe's
//! bytes hold the other tracks too. The bit rates the file states take them out, when they're
//! worth trusting.

use std::{io::SeekFrom, path::Path, time::Duration};

use anyhow::Context;
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncSeekExt, BufReader},
};

use super::{Keyframe, StatedBitRates, VideoTrackPlace};

/// How far the bit rates a file states may be from the one its Cues count, as a share of it, for
/// them to say what each track takes up: ffmpeg keeps the tags of a track it re-encodes, which then
/// state a bit rate the file no longer holds
const STATED_BIT_RATES_TOLERANCE: f64 = 0.03;

/// The IDs of the EBML elements this module reads, as files write them, marker bits included
mod element {
    pub(super) const SEGMENT: u32 = 0x1853_8067;
    pub(super) const SEEK_HEAD: u32 = 0x114D_9B74;
    pub(super) const SEEK: u32 = 0x0000_4DBB;
    pub(super) const SEEK_ID: u32 = 0x0000_53AB;
    pub(super) const SEEK_POSITION: u32 = 0x0000_53AC;
    pub(super) const INFO: u32 = 0x1549_A966;
    pub(super) const TIMESTAMP_SCALE: u32 = 0x002A_D7B1;
    pub(super) const TRACKS: u32 = 0x1654_AE6B;
    pub(super) const TRACK_ENTRY: u32 = 0x0000_00AE;
    pub(super) const TRACK_NUMBER: u32 = 0x0000_00D7;
    pub(super) const TRACK_TYPE: u32 = 0x0000_0083;
    pub(super) const CLUSTER: u32 = 0x1F43_B675;
    pub(super) const CUES: u32 = 0x1C53_BB6B;
    pub(super) const CUE_POINT: u32 = 0x0000_00BB;
    pub(super) const CUE_TIME: u32 = 0x0000_00B3;
    pub(super) const CUE_TRACK_POSITIONS: u32 = 0x0000_00B7;
    pub(super) const CUE_TRACK: u32 = 0x0000_00F7;
    pub(super) const CUE_CLUSTER_POSITION: u32 = 0x0000_00F1;
    pub(super) const CUE_RELATIVE_POSITION: u32 = 0x0000_00F0;
}

/// What Matroska calls a video track
const VIDEO_TRACK_TYPE: u64 = 1;

/// The nanoseconds one unit of a file's times lasts, unless its Info says another scale
const DEFAULT_TIMESTAMP_SCALE: u64 = 1_000_000;

/// Returns the Keyframes that the file's Cues list for the video track at this place among its
/// video tracks, with the bytes of the video each one holds, which the bit rates the file states
/// take the other tracks out of.
///
/// It fails when the file indexes no Keyframe of the track, such as one written as it was recorded.
pub(super) async fn read_keyframes(
    path: &Path,
    video_track: VideoTrackPlace,
    bit_rates: Option<&StatedBitRates>,
) -> anyhow::Result<Vec<Keyframe>> {
    let mut file = Reader::open(path).await?;

    let file_end = file.size;
    let mut segment = None;
    while let Some(element) = file.next_element(file_end).await? {
        if element.id == element::SEGMENT {
            segment = Some(element);
            break;
        }
        file.seek_to(element.end).await?;
    }
    let segment = segment.context("the file holds no Matroska Segment")?;

    let index = read_index(&mut file, &segment).await?;
    let keyframes = index.keyframes(video_track)?;
    Ok(video_bytes_of(&keyframes, bit_rates))
}

/// What the file says of its Keyframes, with everything the Cues need to be read.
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
    /// Returns the Keyframes of the video track at this place among the file's video tracks, with
    /// the bytes of the file each one starts.
    ///
    /// It fails when the index lists no Keyframe of the track.
    fn keyframes(&self, video_track: VideoTrackPlace) -> anyhow::Result<Vec<FileKeyframe>> {
        let track_number = *video_track
            .among(&self.video_track_numbers)
            .context("the file lists other video tracks than ffprobe found")?;
        let mut cues: Vec<&Cue> = self
            .cues
            .iter()
            .filter(|cue| cue.track_number == track_number)
            .collect();
        // A file can list its Cues in any order, and list two for one moment of the video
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

/// Returns the Keyframes with the bytes of the video alone, which the bit rates the file states
/// take the other tracks out of, or with every byte between two Keyframes when it states none
/// worth trusting.
fn video_bytes_of(keyframes: &[FileKeyframe], bit_rates: Option<&StatedBitRates>) -> Vec<Keyframe> {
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
    bit_rates: &StatedBitRates,
) -> Option<Vec<Keyframe>> {
    let first = keyframes.first()?;
    let played = bit_rates.tracks_end.checked_sub(first.time)?.as_secs_f64();
    let file_bytes: u64 = keyframes.iter().map(|keyframe| keyframe.file_bytes).sum();
    let file_bit_rate = bytes_as_bits(file_bytes) / played;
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
            .map_or(bit_rates.tracks_end, |next| next.time);
        let shows_for = ends.saturating_sub(keyframe.time).as_secs_f64();
        let video_bytes = bytes_as_f64(keyframe.file_bytes) - other_bytes_per_second * shows_for;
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

/// Returns the bytes as the bits they hold, to count a bit rate with.
#[expect(clippy::cast_precision_loss, reason = "a file is far below 2^53 bytes")]
fn bytes_as_bits(bytes: u64) -> f64 {
    bytes as f64 * 8.0
}

/// Returns the bytes as a number to take other bytes out of.
#[expect(clippy::cast_precision_loss, reason = "a file is far below 2^53 bytes")]
fn bytes_as_f64(bytes: u64) -> f64 {
    bytes as f64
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

/// Reads what the Segment says of the Keyframes: the file's time scale, its video tracks, its Cues
/// and where its Clusters end.
async fn read_index(file: &mut Reader, segment: &Element) -> anyhow::Result<Index> {
    let places = read_segment_places(file, segment).await?;

    let mut index = Index {
        timestamp_scale: DEFAULT_TIMESTAMP_SCALE,
        video_track_numbers: Vec::new(),
        cues: Vec::new(),
        clusters_end: places.clusters_end(),
    };

    if let Some(info) = read_segment_element(file, &places, element::INFO, segment).await?
        && let Some(scale) = read_timestamp_scale(file, &info).await?
    {
        index.timestamp_scale = scale;
    }
    if let Some(tracks) = read_segment_element(file, &places, element::TRACKS, segment).await? {
        index.video_track_numbers = read_video_track_numbers(file, &tracks).await?;
    }
    if let Some(cues) = read_segment_element(file, &places, element::CUES, segment).await? {
        index.cues = read_cues(file, &cues, segment.start).await?;
    }

    Ok(index)
}

/// Where the Segment keeps the elements this module reads, and where its first Cluster starts.
struct SegmentPlaces {
    /// What each element is, and where it starts in the file, the Clusters left out
    elements: Vec<(u32, u64)>,
    first_cluster: Option<u64>,
    segment_end: u64,
}

impl SegmentPlaces {
    /// Returns where the element of this kind starts in the file, or None when the Segment holds
    /// none. The places the Segment was walked for win over those its `SeekHead` gives.
    fn place_of(&self, id: u32) -> Option<u64> {
        self.elements
            .iter()
            .find(|(element_id, _)| *element_id == id)
            .map(|(_, place)| *place)
    }

    /// Returns where the Clusters end: the first element after them, such as the Cues when they
    /// follow the frames, else the end of the Segment. A Keyframe in the last Cluster holds the
    /// bytes up to there.
    fn clusters_end(&self) -> u64 {
        let Some(first_cluster) = self.first_cluster else {
            return self.segment_end;
        };
        self.elements
            .iter()
            .map(|(_, place)| *place)
            .filter(|place| *place > first_cluster)
            .min()
            .unwrap_or(self.segment_end)
    }

    /// Remembers where an element of the Segment starts, unless it was found already.
    fn remember(&mut self, id: u32, place: u64) {
        if place < self.segment_end && self.place_of(id).is_none() {
            self.elements.push((id, place));
        }
    }
}

/// Returns where the Segment keeps its Info, Tracks and Cues, and where its first Cluster starts.
///
/// The elements before the first Cluster are walked, and the `SeekHead` among them says where
/// those after the Clusters sit: a file's frames fill about 1,500 Clusters an hour, whose headers
/// are never read. A Segment whose `SeekHead` leaves its Cues out is walked whole instead, one
/// Cluster header at a time.
async fn read_segment_places(
    file: &mut Reader,
    segment: &Element,
) -> anyhow::Result<SegmentPlaces> {
    let mut places = SegmentPlaces {
        elements: Vec::new(),
        first_cluster: None,
        segment_end: segment.end,
    };
    walk_segment(file, segment.start, segment, &mut places, true).await?;

    if let Some(seek_head) =
        read_segment_element(file, &places, element::SEEK_HEAD, segment).await?
    {
        read_seek_head(file, &seek_head, segment.start, &mut places).await?;
    }

    if places.place_of(element::CUES).is_none()
        && let Some(first_cluster) = places.first_cluster
    {
        walk_segment(file, first_cluster, segment, &mut places, false).await?;
    }

    Ok(places)
}

/// Walks the Segment's elements from this place in the file, and remembers where each one starts,
/// stopping at its first Cluster when asked: what follows the Clusters is worth walking to only
/// without a `SeekHead` that points past them.
async fn walk_segment(
    file: &mut Reader,
    from: u64,
    segment: &Element,
    places: &mut SegmentPlaces,
    stop_at_the_first_cluster: bool,
) -> anyhow::Result<()> {
    file.seek_to(from).await?;
    while let Some(element) = file.next_element(segment.end).await? {
        if element.id == element::CLUSTER {
            places.first_cluster.get_or_insert(element.at);
            if stop_at_the_first_cluster {
                return Ok(());
            }
        } else {
            places.remember(element.id, element.at);
        }
        file.seek_to(element.end).await?;
    }
    Ok(())
}

/// Remembers where the `SeekHead` says each of the Segment's elements starts: it writes their
/// places from the start of the Segment's content.
async fn read_seek_head(
    file: &mut Reader,
    seek_head: &Element,
    segment_start: u64,
    places: &mut SegmentPlaces,
) -> anyhow::Result<()> {
    while let Some(element) = file.next_element(seek_head.end).await? {
        if element.id == element::SEEK
            && let Some((id, place)) = read_seek(file, &element).await?
        {
            places.remember(id, segment_start.saturating_add(place));
        }
        file.seek_to(element.end).await?;
    }
    Ok(())
}

/// Returns what one entry of the `SeekHead` points to: the kind of element, and where it starts
/// from the start of the Segment's content, or None when the file leaves either out.
async fn read_seek(file: &mut Reader, seek: &Element) -> anyhow::Result<Option<(u32, u64)>> {
    let mut id = None;
    let mut place = None;
    while let Some(element) = file.next_element(seek.end).await? {
        match element.id {
            // An element's ID, as files write it, marker bits included
            element::SEEK_ID => id = u32::try_from(file.read_unsigned(&element).await?).ok(),
            element::SEEK_POSITION => place = Some(file.read_unsigned(&element).await?),
            _ => {}
        }
        file.seek_to(element.end).await?;
    }
    Ok(id.zip(place))
}

/// Returns the Segment's element of this kind, or None when the Segment holds none, or holds
/// another element where it says this one is, as a `SeekHead` written for another file does.
async fn read_segment_element(
    file: &mut Reader,
    places: &SegmentPlaces,
    id: u32,
    segment: &Element,
) -> anyhow::Result<Option<Element>> {
    let Some(place) = places.place_of(id) else {
        return Ok(None);
    };

    file.seek_to(place).await?;
    let Some(element) = file.next_element(segment.end).await? else {
        return Ok(None);
    };
    Ok((element.id == id).then_some(element))
}

/// Returns the nanoseconds one unit of the file's times lasts, or None when its Info leaves it out.
async fn read_timestamp_scale(file: &mut Reader, info: &Element) -> anyhow::Result<Option<u64>> {
    let mut scale = None;
    while let Some(element) = file.next_element(info.end).await? {
        if element.id == element::TIMESTAMP_SCALE {
            scale = Some(file.read_unsigned(&element).await?);
        }
        file.seek_to(element.end).await?;
    }
    Ok(scale.filter(|scale| *scale > 0))
}

/// Returns the number of each video track, in the order the file lists them, which is the order
/// ffprobe gives them: Matroska numbers its tracks its own way, and the Cues name them by number.
async fn read_video_track_numbers(file: &mut Reader, tracks: &Element) -> anyhow::Result<Vec<u64>> {
    let mut numbers = Vec::new();
    while let Some(element) = file.next_element(tracks.end).await? {
        if element.id == element::TRACK_ENTRY
            && let Some(number) = read_video_track_number(file, &element).await?
        {
            numbers.push(number);
        }
        file.seek_to(element.end).await?;
    }
    Ok(numbers)
}

/// Returns the track's number, or None when it isn't a video track.
async fn read_video_track_number(
    file: &mut Reader,
    entry: &Element,
) -> anyhow::Result<Option<u64>> {
    let mut number = None;
    let mut is_video = false;
    while let Some(element) = file.next_element(entry.end).await? {
        match element.id {
            element::TRACK_NUMBER => number = Some(file.read_unsigned(&element).await?),
            element::TRACK_TYPE => {
                is_video = file.read_unsigned(&element).await? == VIDEO_TRACK_TYPE;
            }
            _ => {}
        }
        file.seek_to(element.end).await?;
    }
    Ok(number.filter(|_| is_video))
}

/// Returns the Cues the index holds, in the order it lists them, with their positions in the file:
/// the index writes them from the start of the Segment's content.
async fn read_cues(
    file: &mut Reader,
    cues: &Element,
    segment_start: u64,
) -> anyhow::Result<Vec<Cue>> {
    let mut read = Vec::new();
    while let Some(element) = file.next_element(cues.end).await? {
        if element.id == element::CUE_POINT {
            read_cue_point(file, &element, segment_start, &mut read).await?;
        }
        file.seek_to(element.end).await?;
    }
    Ok(read)
}

/// Reads a Cue Point: when a Keyframe shows, and where it is in each track that has one then.
///
/// A file can write a Cue Point's time after the places it holds, so its places wait until the
/// whole Cue Point is read.
async fn read_cue_point(
    file: &mut Reader,
    point: &Element,
    segment_start: u64,
    cues: &mut Vec<Cue>,
) -> anyhow::Result<()> {
    let mut time = None;
    let mut places = Vec::new();
    while let Some(element) = file.next_element(point.end).await? {
        match element.id {
            element::CUE_TIME => time = Some(file.read_unsigned(&element).await?),
            element::CUE_TRACK_POSITIONS => {
                places.extend(read_cue_track_position(file, &element).await?);
            }
            _ => {}
        }
        file.seek_to(element.end).await?;
    }

    // A Cue Point without a time says nothing, as does a place without one
    if let Some(time) = time {
        cues.extend(places.into_iter().map(|(track_number, position)| Cue {
            track_number,
            time,
            position: segment_start.saturating_add(position),
        }));
    }
    Ok(())
}

/// Returns the track a Cue Point names and where its Keyframe starts, from the start of the
/// Segment's content, or None when the file leaves out the track or its Cluster.
///
/// One Cluster can hold several Keyframes, which a Cue Point tells apart by their place in it. It
/// counts from the Cluster's content, a few bytes after the Cluster starts, which is close enough:
/// a Keyframe's bytes are those between two such places.
async fn read_cue_track_position(
    file: &mut Reader,
    positions: &Element,
) -> anyhow::Result<Option<(u64, u64)>> {
    let mut track_number = None;
    let mut cluster_position = None;
    let mut place_in_cluster = 0;
    while let Some(element) = file.next_element(positions.end).await? {
        match element.id {
            element::CUE_TRACK => track_number = Some(file.read_unsigned(&element).await?),
            element::CUE_CLUSTER_POSITION => {
                cluster_position = Some(file.read_unsigned(&element).await?);
            }
            element::CUE_RELATIVE_POSITION => {
                place_in_cluster = file.read_unsigned(&element).await?;
            }
            _ => {}
        }
        file.seek_to(element.end).await?;
    }

    Ok(track_number
        .zip(cluster_position)
        .map(|(track_number, cluster)| (track_number, cluster.saturating_add(place_in_cluster))))
}

/// An element of the file: what it is, where it starts, and where its content starts and ends.
struct Element {
    id: u32,
    /// Where it starts in the file, which a `SeekHead` points to
    at: u64,
    start: u64,
    end: u64,
}

/// A file being read as EBML elements, one after the other.
struct Reader {
    file: BufReader<File>,
    /// Where reading got to, in bytes from the start of the file
    position: u64,
    size: u64,
}

impl Reader {
    async fn open(path: &Path) -> anyhow::Result<Self> {
        let file = File::open(path)
            .await
            .context("failed to open the video to read its index")?;
        let size = file
            .metadata()
            .await
            .context("failed to measure the video")?
            .len();
        Ok(Self {
            file: BufReader::new(file),
            position: 0,
            size,
        })
    }

    /// Returns the element reading is at, or None once it reached `end`, the end of the element
    /// holding it. Reading then goes on at the element's content.
    async fn next_element(&mut self, end: u64) -> anyhow::Result<Option<Element>> {
        if self.position >= end {
            return Ok(None);
        }
        let at = self.position;
        let Some(id) = self.read_id().await? else {
            return Ok(None);
        };
        let size = self.read_size().await?;

        let start = self.position;
        // An element whose length the file leaves out, such as a Segment still being recorded,
        // runs to the end of the element holding it, and so does one that claims to run further
        let element_end = size.map_or(end, |size| start.saturating_add(size).min(end));
        Ok(Some(Element {
            id,
            at,
            start,
            end: element_end,
        }))
    }

    /// Returns the number an element holds, such as a Cue's time.
    async fn read_unsigned(&mut self, element: &Element) -> anyhow::Result<u64> {
        self.seek_to(element.start).await?;
        let length = element.end - element.start;
        anyhow::ensure!(length <= 8, "an EBML number is longer than 8 bytes");

        let mut value = 0;
        for _ in 0..length {
            value = (value << 8) | u64::from(self.read_byte().await?);
        }
        Ok(value)
    }

    /// Moves reading to this place in the file.
    async fn seek_to(&mut self, position: u64) -> anyhow::Result<()> {
        if self.position == position {
            return Ok(());
        }
        self.file
            .seek(SeekFrom::Start(position))
            .await
            .context("failed to move through the video")?;
        self.position = position;
        Ok(())
    }

    /// Reads an element's ID, as files write it, marker bits included, such as 0x1A45DFA3, or None
    /// at the end of the file.
    async fn read_id(&mut self) -> anyhow::Result<Option<u32>> {
        let Some(first) = self.read_byte_or_end().await? else {
            return Ok(None);
        };
        // The zeroes before its first 1 say how many bytes follow
        let length = first.leading_zeros() + 1;
        anyhow::ensure!(length <= 4, "an EBML element's ID is longer than 4 bytes");

        let mut id = u32::from(first);
        for _ in 1..length {
            id = (id << 8) | u32::from(self.read_byte().await?);
        }
        Ok(Some(id))
    }

    /// Reads how long an element's content is, or None when the file doesn't say.
    async fn read_size(&mut self) -> anyhow::Result<Option<u64>> {
        let first = self.read_byte().await?;
        let length = first.leading_zeros() + 1;
        anyhow::ensure!(
            length <= 8,
            "an EBML element's length is longer than 8 bytes"
        );

        // The marker bit, and the zeroes before it, aren't part of the number
        let mut size = u64::from(first & 0xFFu8.checked_shr(length).unwrap_or(0));
        for _ in 1..length {
            size = (size << 8) | u64::from(self.read_byte().await?);
        }

        // All ones: the file doesn't say how long the element is
        let is_unknown = size == (1 << (7 * length)) - 1;
        Ok((!is_unknown).then_some(size))
    }

    async fn read_byte(&mut self) -> anyhow::Result<u8> {
        self.read_byte_or_end()
            .await?
            .context("the video ends in the middle of an element")
    }

    /// Returns the next byte, or None at the end of the file.
    async fn read_byte_or_end(&mut self) -> anyhow::Result<Option<u8>> {
        let mut byte = [0; 1];
        let read = self
            .file
            .read(&mut byte)
            .await
            .context("failed to read the video")?;
        if read == 0 {
            return Ok(None);
        }
        self.position += 1;
        Ok(Some(byte[0]))
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use tempfile::NamedTempFile;

    use super::*;

    /// A video track, as a Track Entry's content
    fn video_track(number: u8) -> Vec<u8> {
        let mut content = element(element::TRACK_NUMBER, vec![number]);
        content.extend(element(element::TRACK_TYPE, vec![1]));
        content
    }

    /// An audio track, as a Track Entry's content
    fn audio_track(number: u8) -> Vec<u8> {
        let mut content = element(element::TRACK_NUMBER, vec![number]);
        content.extend(element(element::TRACK_TYPE, vec![2]));
        content
    }

    /// A Cue Point: a Keyframe of the track at this time, in a Cluster at this place in the
    /// Segment's content.
    fn cue(track: u8, time: u8, position: u8) -> Vec<u8> {
        let mut point = element(element::CUE_TIME, vec![time]);
        point.extend(element(
            element::CUE_TRACK_POSITIONS,
            track_positions(track, position, None),
        ));
        element(element::CUE_POINT, point)
    }

    /// The same Cue Point, with the Keyframe's place in its Cluster
    fn cue_in_cluster(track: u8, time: u8, position: u8, place_in_cluster: u8) -> Vec<u8> {
        let mut point = element(element::CUE_TIME, vec![time]);
        point.extend(element(
            element::CUE_TRACK_POSITIONS,
            track_positions(track, position, Some(place_in_cluster)),
        ));
        element(element::CUE_POINT, point)
    }

    /// The same Cue Point, written with its places before its time, as some files do
    fn cue_with_the_time_last(track: u8, time: u8, position: u8) -> Vec<u8> {
        let mut point = element(
            element::CUE_TRACK_POSITIONS,
            track_positions(track, position, None),
        );
        point.extend(element(element::CUE_TIME, vec![time]));
        element(element::CUE_POINT, point)
    }

    /// Where a Keyframe of the track sits: its Cluster's place in the Segment's content, and its
    /// own place in that Cluster, when the file gives it.
    fn track_positions(track: u8, position: u8, place_in_cluster: Option<u8>) -> Vec<u8> {
        let mut content = element(element::CUE_TRACK, vec![track]);
        content.extend(element(element::CUE_CLUSTER_POSITION, vec![position]));
        if let Some(place) = place_in_cluster {
            content.extend(element(element::CUE_RELATIVE_POSITION, vec![place]));
        }
        content
    }

    /// A `SeekHead` saying where the Cues sit in the Segment's content
    fn seek_head(cues_at: u32) -> Vec<u8> {
        let mut seek = element(element::SEEK_ID, element::CUES.to_be_bytes().to_vec());
        seek.extend(element(
            element::SEEK_POSITION,
            cues_at.to_be_bytes().to_vec(),
        ));
        element(element::SEEK_HEAD, element(element::SEEK, seek))
    }

    /// An element: its ID, how long its content is, and the content.
    fn element(id: u32, content: Vec<u8>) -> Vec<u8> {
        let mut bytes: Vec<u8> = id
            .to_be_bytes()
            .into_iter()
            .skip_while(|b| *b == 0)
            .collect();
        // A length on 8 bytes, the longest EBML allows, which any length fits
        bytes.push(0x01);
        let length = u64::try_from(content.len()).unwrap();
        bytes.extend(&length.to_be_bytes()[1..]);
        bytes.extend(content);
        bytes
    }

    /// Writes a Matroska file whose Segment holds these elements, and returns it.
    fn file(segment: Vec<u8>) -> NamedTempFile {
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(&element(0x1A45_DFA3, vec![0; 4])).unwrap();
        file.write_all(&element(element::SEGMENT, segment)).unwrap();
        file.flush().unwrap();
        file
    }

    /// Returns the Keyframes the file's index lists for the video track at this place, of the
    /// video tracks ffprobe counted, with every byte between two of them counted as video.
    async fn keyframes(
        file: &NamedTempFile,
        position: usize,
        count: usize,
    ) -> anyhow::Result<Vec<Keyframe>> {
        read_keyframes(file.path(), VideoTrackPlace { position, count }, None).await
    }

    /// Returns a Segment whose times are in milliseconds, holding these Track Entries, a Cluster
    /// of this length, and these Cue Points.
    fn segment_with(cluster_length: usize, tracks: Vec<u8>, cues: Vec<u8>) -> Vec<u8> {
        let mut segment = element(
            element::INFO,
            element(element::TIMESTAMP_SCALE, vec![0x0F, 0x42, 0x40]),
        );
        segment.extend(element(element::TRACKS, tracks));
        segment.extend(element(element::CLUSTER, vec![0; cluster_length]));
        segment.extend(element(element::CUES, cues));
        segment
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

    #[tokio::test]
    async fn reads_when_each_keyframe_shows_and_the_bytes_it_starts() {
        let tracks = element(element::TRACK_ENTRY, video_track(1));
        let mut cues = cue(1, 0, 0);
        cues.extend(cue(1, 10, 100));
        let file = file(segment_with(200, tracks, cues));

        let keyframes = keyframes(&file, 0, 1).await.unwrap();

        // The time scale makes a unit a millisecond, and the last Keyframe runs to the end of the
        // Cluster, 200 bytes of content after its start
        assert_eq!(keyframes[0].time, Duration::from_millis(0));
        assert_eq!(keyframes[1].time, Duration::from_millis(10));
        assert_eq!(keyframes[0].bytes, 100);
        assert!(keyframes[1].bytes > 100, "{}", keyframes[1].bytes);
    }

    #[tokio::test]
    async fn gives_each_keyframe_of_a_cluster_its_own_bytes() {
        let tracks = element(element::TRACK_ENTRY, video_track(1));
        // Two Keyframes of one Cluster, which only their places in it tell apart
        let mut cues = cue_in_cluster(1, 0, 0, 10);
        cues.extend(cue_in_cluster(1, 10, 0, 60));
        let file = file(segment_with(200, tracks, cues));

        let keyframes = keyframes(&file, 0, 1).await.unwrap();

        assert_eq!(keyframes[0].bytes, 50);
        assert!(keyframes[1].bytes > 0, "{}", keyframes[1].bytes);
    }

    #[tokio::test]
    async fn reads_a_cue_point_whose_time_comes_after_its_places() {
        let tracks = element(element::TRACK_ENTRY, video_track(1));
        let mut cues = cue_with_the_time_last(1, 0, 0);
        cues.extend(cue_with_the_time_last(1, 10, 100));
        let file = file(segment_with(200, tracks, cues));

        let keyframes = keyframes(&file, 0, 1).await.unwrap();

        assert_eq!(keyframes[0].time, Duration::from_millis(0));
        assert_eq!(keyframes[1].time, Duration::from_millis(10));
    }

    #[tokio::test]
    async fn reads_the_cues_its_seek_head_points_to_without_walking_the_clusters() {
        let info = element(
            element::INFO,
            element(element::TIMESTAMP_SCALE, vec![0x0F, 0x42, 0x40]),
        );
        let tracks = element(
            element::TRACKS,
            element(element::TRACK_ENTRY, video_track(1)),
        );
        // A Cluster that doesn't say how long it is: only the SeekHead can tell where the Cues
        // that follow it start
        let mut cluster = vec![0x1F, 0x43, 0xB6, 0x75, 0xFF];
        cluster.extend([0; 200]);
        let mut cue_points = cue(1, 0, 0);
        cue_points.extend(cue(1, 10, 100));
        let cues = element(element::CUES, cue_points);
        let cues_at =
            u32::try_from(seek_head(0).len() + info.len() + tracks.len() + cluster.len()).unwrap();

        let mut segment = seek_head(cues_at);
        segment.extend(info);
        segment.extend(tracks);
        segment.extend(cluster);
        segment.extend(cues);
        let keyframes = keyframes(&file(segment), 0, 1).await.unwrap();

        assert_eq!(keyframes[0].time, Duration::from_millis(0));
        assert_eq!(keyframes[1].time, Duration::from_millis(10));
        // The Clusters end where the Cues start, which the last Keyframe holds the bytes up to
        assert_eq!(keyframes[0].bytes, 100);
        assert_eq!(keyframes[1].bytes, u64::from(cues_at) - 100);
    }

    #[tokio::test]
    async fn reads_the_keyframes_of_the_video_track_asked_for() {
        let mut tracks = element(element::TRACK_ENTRY, audio_track(1));
        tracks.extend(element(element::TRACK_ENTRY, video_track(2)));
        tracks.extend(element(element::TRACK_ENTRY, video_track(3)));
        let mut cues = cue(2, 0, 0);
        cues.extend(cue(3, 5, 50));
        cues.extend(cue(2, 10, 100));
        let file = file(segment_with(200, tracks, cues));

        let first = keyframes(&file, 0, 2).await.unwrap();
        let second = keyframes(&file, 1, 2).await.unwrap();

        assert_eq!(first.len(), 2);
        assert_eq!(first[1].time, Duration::from_millis(10));
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].time, Duration::from_millis(5));
    }

    #[tokio::test]
    async fn fails_for_a_file_being_recorded() {
        // A file written as it is recorded doesn't say how long its Clusters are, so what follows
        // them can't be found
        let mut cluster = vec![0x1F, 0x43, 0xB6, 0x75, 0xFF];
        cluster.extend([0; 200]);
        let mut segment = element(
            element::TRACKS,
            element(element::TRACK_ENTRY, video_track(1)),
        );
        segment.extend(cluster);
        segment.extend(element(element::CUES, cue(1, 0, 0)));

        assert!(keyframes(&file(segment), 0, 1).await.is_err());
    }

    #[tokio::test]
    async fn fails_when_the_file_lists_video_tracks_ffprobe_left_out() {
        let mut tracks = element(element::TRACK_ENTRY, video_track(1));
        tracks.extend(element(element::TRACK_ENTRY, video_track(2)));
        let file = file(segment_with(200, tracks, cue(2, 0, 0)));

        // ffprobe gave one stream for the file's two video tracks, so no place names a track
        assert!(keyframes(&file, 0, 1).await.is_err());
    }

    #[tokio::test]
    async fn fails_for_a_file_without_an_index_of_its_video() {
        let tracks = element(element::TRACK_ENTRY, video_track(1));
        let without_cues = file(segment_with(200, tracks.clone(), Vec::new()));
        let of_another_track = file(segment_with(200, tracks, cue(9, 0, 0)));

        assert!(keyframes(&without_cues, 0, 1).await.is_err());
        assert!(keyframes(&of_another_track, 0, 1).await.is_err());
    }

    #[test]
    fn takes_the_other_tracks_out_of_each_keyframes_bytes() {
        // 10 seconds of a file at 800 kbit/s, whose video is 640 kbit/s: a tenth of a second of
        // the rest takes 2000 bytes
        let keyframes = [file_keyframe(0.0, 500_000), file_keyframe(5.0, 500_000)];
        let bit_rates = StatedBitRates {
            tracks_end: Duration::from_secs(10),
            total: 800_000.0,
            video: 640_000.0,
        };

        let video = video_bytes_of(&keyframes, Some(&bit_rates));

        assert_eq!(video, [keyframe(0.0, 400_000), keyframe(5.0, 400_000)]);
    }

    #[test]
    fn counts_every_byte_as_video_when_the_stated_bit_rates_say_otherwise() {
        let keyframes = [file_keyframe(0.0, 500_000), file_keyframe(5.0, 500_000)];
        // A file that states far less than its 800 kbit/s, such as one whose audio was re-encoded
        let stale = StatedBitRates {
            tracks_end: Duration::from_secs(10),
            total: 500_000.0,
            video: 400_000.0,
        };

        let video = video_bytes_of(&keyframes, Some(&stale));

        assert_eq!(video, [keyframe(0.0, 500_000), keyframe(5.0, 500_000)]);
    }

    #[test]
    fn counts_every_byte_as_video_when_a_keyframe_would_hold_none() {
        // A stretch with no video in it: its bytes are the other tracks' alone
        let keyframes = [file_keyframe(0.0, 999_000), file_keyframe(5.0, 1_000)];
        let bit_rates = StatedBitRates {
            tracks_end: Duration::from_secs(10),
            total: 800_000.0,
            video: 640_000.0,
        };

        let video = video_bytes_of(&keyframes, Some(&bit_rates));

        assert_eq!(video, [keyframe(0.0, 999_000), keyframe(5.0, 1_000)]);
    }

    #[test]
    fn counts_every_byte_as_video_without_stated_bit_rates() {
        let keyframes = [file_keyframe(0.0, 500_000), file_keyframe(5.0, 500_000)];

        let video = video_bytes_of(&keyframes, None);

        assert_eq!(video, [keyframe(0.0, 500_000), keyframe(5.0, 500_000)]);
    }
}
