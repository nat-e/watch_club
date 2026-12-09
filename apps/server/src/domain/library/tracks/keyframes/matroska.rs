//! The Matroska index: the Cues that a Matroska or `WebM` file writes so that players can seek in
//! it. They say when each Keyframe of a track shows and where it sits in the file, so reading them
//! gives a video's Keyframes in a moment, without reading the video itself.
//!
//! A Matroska file is a tree of EBML elements, each written as its ID, its length and its content.
//! This module walks that tree down to the few elements that say where the Keyframes are, and
//! seeks over the rest, the video's own data above all. A file written as it was recorded has no
//! index, and gives none.

use std::{io::SeekFrom, path::Path, time::Duration};

use anyhow::Context;
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncSeekExt, BufReader},
};

use super::{Keyframe, VideoTrackPlace};

/// The IDs of the EBML elements this module reads, as files write them, marker bits included
mod element {
    pub(super) const SEGMENT: u32 = 0x1853_8067;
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
}

/// What Matroska calls a video track
const VIDEO_TRACK_TYPE: u64 = 1;

/// The nanoseconds one unit of a file's times lasts, unless its Info says another scale
const DEFAULT_TIMESTAMP_SCALE: u64 = 1_000_000;

/// Returns the Keyframes that the file's index lists for the video track at this place among its
/// video tracks, or None when the file has no index of them, such as one written as it was
/// recorded.
pub(super) async fn read_keyframes(
    path: &Path,
    video_track: VideoTrackPlace,
) -> anyhow::Result<Option<Vec<Keyframe>>> {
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
    let Some(segment) = segment else {
        return Ok(None);
    };

    let index = read_index(&mut file, &segment).await?;
    Ok(index.keyframes(video_track))
}

/// What the file says of its Keyframes, with everything the Cues need to be read.
struct Index {
    /// The nanoseconds one unit of its times lasts
    timestamp_scale: u64,
    /// The number of each of its video tracks, in the order it lists them
    video_track_numbers: Vec<u64>,
    cues: Vec<Cue>,
    /// Where its last Cluster ends in the file: where the tracks' data stops
    clusters_end: u64,
}

/// What the index says of one Keyframe of one track: when it shows, in the file's time units, and
/// where the Cluster holding it starts in the file.
struct Cue {
    track_number: u64,
    time: u64,
    position: u64,
}

impl Index {
    /// Returns the Keyframes of the video track at this place among the file's video tracks, or
    /// None when the index lists none for it.
    fn keyframes(&self, video_track: VideoTrackPlace) -> Option<Vec<Keyframe>> {
        // A place only names a track while the file lists the video tracks ffprobe found, as each
        // of its tracks gives a stream. Another count means they can't be matched
        if self.video_track_numbers.len() != video_track.count {
            return None;
        }
        let track_number = *self.video_track_numbers.get(video_track.position)?;
        let cues: Vec<&Cue> = self
            .cues
            .iter()
            .filter(|cue| cue.track_number == track_number)
            .collect();
        if cues.is_empty() {
            return None;
        }

        let keyframes = cues
            .iter()
            .enumerate()
            .map(|(place, cue)| {
                // The index says where each Keyframe's Cluster starts, so a Keyframe's bytes are
                // those of the file up to the next one, the other tracks' included: a Matroska
                // file interleaves them, and says nowhere how many bytes each of them takes
                let next_position = cues
                    .get(place + 1)
                    .map_or(self.clusters_end, |next| next.position);
                Keyframe {
                    time: Duration::from_nanos(cue.time.saturating_mul(self.timestamp_scale)),
                    bytes: next_position.saturating_sub(cue.position),
                }
            })
            .collect();
        Some(keyframes)
    }
}

/// Reads what the Segment's elements say of the Keyframes: the file's time scale, its video
/// tracks, its Cues and where its Clusters end.
async fn read_index(file: &mut Reader, segment: &Element) -> anyhow::Result<Index> {
    let mut index = Index {
        timestamp_scale: DEFAULT_TIMESTAMP_SCALE,
        video_track_numbers: Vec::new(),
        cues: Vec::new(),
        clusters_end: segment.end,
    };

    while let Some(element) = file.next_element(segment.end).await? {
        match element.id {
            element::INFO => {
                if let Some(scale) = read_timestamp_scale(file, &element).await? {
                    index.timestamp_scale = scale;
                }
            }
            element::TRACKS => {
                index.video_track_numbers = read_video_track_numbers(file, &element).await?;
            }
            element::CUES => index.cues = read_cues(file, &element, segment.start).await?,
            element::CLUSTER => index.clusters_end = element.end,
            _ => {}
        }
        file.seek_to(element.end).await?;
    }

    Ok(index)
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
async fn read_cue_point(
    file: &mut Reader,
    point: &Element,
    segment_start: u64,
    cues: &mut Vec<Cue>,
) -> anyhow::Result<()> {
    let mut time = None;
    while let Some(element) = file.next_element(point.end).await? {
        match element.id {
            element::CUE_TIME => time = Some(file.read_unsigned(&element).await?),
            element::CUE_TRACK_POSITIONS => {
                let position = read_cue_track_position(file, &element).await?;
                // A Cue Point without a time says nothing, as does a track's position without one
                if let (Some(time), Some((track_number, cluster_position))) = (time, position) {
                    cues.push(Cue {
                        track_number,
                        time,
                        position: segment_start.saturating_add(cluster_position),
                    });
                }
            }
            _ => {}
        }
        file.seek_to(element.end).await?;
    }
    Ok(())
}

/// Returns the track a Cue Point names and where its Cluster starts, from the start of the
/// Segment's content, or None when the file leaves either out.
async fn read_cue_track_position(
    file: &mut Reader,
    positions: &Element,
) -> anyhow::Result<Option<(u64, u64)>> {
    let mut track_number = None;
    let mut cluster_position = None;
    while let Some(element) = file.next_element(positions.end).await? {
        match element.id {
            element::CUE_TRACK => track_number = Some(file.read_unsigned(&element).await?),
            element::CUE_CLUSTER_POSITION => {
                cluster_position = Some(file.read_unsigned(&element).await?);
            }
            _ => {}
        }
        file.seek_to(element.end).await?;
    }
    Ok(track_number.zip(cluster_position))
}

/// An element of the file: what it is, and where its content starts and ends.
struct Element {
    id: u32,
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
        let mut track_positions = element(element::CUE_TRACK, vec![track]);
        track_positions.extend(element(element::CUE_CLUSTER_POSITION, vec![position]));
        point.extend(element(element::CUE_TRACK_POSITIONS, track_positions));
        element(element::CUE_POINT, point)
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
    /// video tracks ffprobe counted.
    async fn keyframes(
        file: &NamedTempFile,
        position: usize,
        count: usize,
    ) -> Option<Vec<Keyframe>> {
        read_keyframes(file.path(), VideoTrackPlace { position, count })
            .await
            .unwrap()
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
    async fn gives_nothing_for_a_file_being_recorded() {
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

        assert!(keyframes(&file(segment), 0, 1).await.is_none());
    }

    #[tokio::test]
    async fn gives_nothing_when_the_file_lists_video_tracks_ffprobe_left_out() {
        let mut tracks = element(element::TRACK_ENTRY, video_track(1));
        tracks.extend(element(element::TRACK_ENTRY, video_track(2)));
        let file = file(segment_with(200, tracks, cue(2, 0, 0)));

        // ffprobe gave one stream for the file's two video tracks, so no place names a track
        assert!(keyframes(&file, 0, 1).await.is_none());
    }

    #[tokio::test]
    async fn gives_nothing_for_a_file_without_an_index_of_its_video() {
        let tracks = element(element::TRACK_ENTRY, video_track(1));
        let without_cues = file(segment_with(200, tracks.clone(), Vec::new()));
        let of_another_track = file(segment_with(200, tracks, cue(9, 0, 0)));

        assert!(keyframes(&without_cues, 0, 1).await.is_none());
        assert!(keyframes(&of_another_track, 0, 1).await.is_none());
    }
}
