//! The index of an AVI: the `idx1` table at the end of the file, which lists every chunk of every
//! track with its bytes and whether it holds a Keyframe. A file over 1 GB writes one index per
//! track instead, as `OpenDML` describes, which a super index in the track's header points to.
//!
//! An AVI holds one chunk per frame, and every frame of a track lasts the same time, so a frame's
//! place among its track's chunks says when it shows: the track's header gives how long a frame
//! lasts. Reading the index reads the table alone, never the frames.

use std::{path::Path, time::Duration};

use anyhow::Context;

use super::{Keyframe, VideoTrackPlace, file::FileReader};

/// The header of a chunk: what it is, then how long its content is
const CHUNK_HEADER_LENGTH: u64 = 8;

/// What a `LIST` chunk's content starts with: the kind of list it is, such as `hdrl`
const LIST_TYPE_LENGTH: u64 = 4;

/// What a track's header holds, of which this module reads the kind of track, and the units of
/// time a frame lasts
const STREAM_HEADER_LENGTH: u64 = 32;

/// One chunk of the `idx1` table: its name, its flags, where it starts and how long it is
const IDX1_ENTRY_LENGTH: usize = 16;

/// The flag an `idx1` entry carries when its chunk holds a Keyframe
const IDX1_KEYFRAME_FLAG: u32 = 0x10;

/// What an `OpenDML` index starts with, of which this module reads the kind of index and the chunks
/// it holds
const OPEN_DML_HEADER_LENGTH: u64 = 24;

/// One chunk of an `OpenDML` index: where it starts, then how long it is
const OPEN_DML_ENTRY_LENGTH: usize = 8;

/// One index of a super index: where it sits, how long it is and the frames it holds
const SUPER_INDEX_ENTRY_LENGTH: usize = 16;

/// What a super index calls itself: an index of indexes, rather than one of chunks
const SUPER_INDEX_TYPE: u8 = 0;

/// What an `OpenDML` index of a track's chunks calls itself
const CHUNK_INDEX_TYPE: u8 = 1;

/// The bit an `OpenDML` index sets on a chunk's length when it holds no Keyframe
const OPEN_DML_NOT_A_KEYFRAME: u32 = 0x8000_0000;

/// The longest index this module reads into memory: one chunk of a film holds a few hundred
/// thousand frames, of 16 bytes each
const INDEX_MAX_LENGTH: u64 = 128 * 1024 * 1024;

/// Returns the Keyframes of the video track at this place among the file's video tracks, with the
/// bytes of its own frames each one holds, up to the next.
///
/// It fails when the file indexes none of its chunks, as one still being written doesn't.
pub(super) async fn read_keyframes(
    path: &Path,
    video_track: VideoTrackPlace,
) -> anyhow::Result<Vec<Keyframe>> {
    let mut file = FileReader::open(path).await?;
    let header = read_header(&mut file).await?;

    let video_tracks: Vec<&TrackHeader> = header
        .tracks
        .iter()
        .filter(|track| track.is_video)
        .collect();
    let track = video_track
        .among(&video_tracks)
        .context("the file holds other video tracks than ffprobe found")?;

    // A file over 1 GB indexes each track on its own, and the table at its end holds its first
    // gigabyte alone
    let frames = if track.indexes.is_empty() {
        let idx1 = header.idx1.context("the file indexes none of its chunks")?;
        read_idx1(&mut file, idx1, track.number).await?
    } else {
        read_open_dml_indexes(&mut file, track).await?
    };

    Ok(keyframes_of(&frames, track.frame_duration))
}

/// What the file's header says: its tracks, in the order it lists them, and where its `idx1` table
/// is.
struct AviHeader {
    tracks: Vec<TrackHeader>,
    idx1: Option<Chunk>,
}

/// What a track's header says: its place among the file's tracks, which the index names its chunks
/// by, how long each of its frames lasts, and where its own indexes are.
struct TrackHeader {
    /// Such as 0 for the chunks named `00dc`
    number: u32,
    is_video: bool,
    frame_duration: Duration,
    /// Where each of its `OpenDML` indexes sits in the file, which only a file over 1 GB writes
    indexes: Vec<u64>,
}

/// Where a chunk's content sits in the file, and how long it is.
#[derive(Clone, Copy)]
struct Chunk {
    start: u64,
    length: u64,
}

/// One chunk of a track, as an index lists it: whether it holds a Keyframe, and its bytes.
struct Frame {
    is_keyframe: bool,
    bytes: u64,
}

/// Reads the file's header: the `hdrl` list, which holds a header per track, and the `idx1` table
/// that follows the frames, seeking over the frames themselves.
async fn read_header(file: &mut FileReader) -> anyhow::Result<AviHeader> {
    let start = read_riff_header(file).await?;

    let mut header = AviHeader {
        tracks: Vec::new(),
        idx1: None,
    };
    let mut position = start.start;
    let end = start.start.saturating_add(start.length).min(file.size);
    while position < end {
        let (name, chunk) = read_chunk_header(file, position).await?;
        if read_list_type(file, chunk, &name).await? == Some(*b"hdrl") {
            header.tracks = read_track_headers(file, chunk).await?;
        } else if name == *b"idx1" {
            header.idx1 = Some(chunk);
        }
        position = next_chunk(chunk);
    }

    Ok(header)
}

/// Returns where the file's first `RIFF` chunk holds its content, which is the file itself: a file
/// over 1 GB writes the rest of its frames in `RIFF` chunks after it, which its tracks' own
/// indexes point into.
async fn read_riff_header(file: &mut FileReader) -> anyhow::Result<Chunk> {
    let header = file
        .read_at(0, 12)
        .await
        .context("the file is too short to be an AVI")?;
    anyhow::ensure!(
        &header[..4] == b"RIFF" && &header[8..12] == b"AVI ",
        "the file isn't an AVI",
    );

    // A file written to a pipe, or cut short, states a length it doesn't hold: the file's own ends
    // the walk then
    let stated_length = u64::from(read_u32(&header[4..8])).saturating_sub(LIST_TYPE_LENGTH);
    let length = if stated_length == 0 {
        file.size
    } else {
        stated_length
    };
    Ok(Chunk { start: 12, length })
}

/// Reads the header of each track the `hdrl` list holds, in the order it lists them.
async fn read_track_headers(
    file: &mut FileReader,
    header_list: Chunk,
) -> anyhow::Result<Vec<TrackHeader>> {
    let mut tracks = Vec::new();

    let mut position = header_list.start + LIST_TYPE_LENGTH;
    let end = header_list.start.saturating_add(header_list.length);
    while position < end {
        let (name, chunk) = read_chunk_header(file, position).await?;
        if read_list_type(file, chunk, &name).await? == Some(*b"strl") {
            let number = u32::try_from(tracks.len()).unwrap_or(u32::MAX);
            tracks.push(read_track_header(file, chunk, number).await?);
        }
        position = next_chunk(chunk);
    }

    Ok(tracks)
}

/// Reads one track's header: its `strh`, which says what it holds and how long its frames last,
/// and its `indx` super index, when it has one.
async fn read_track_header(
    file: &mut FileReader,
    track_list: Chunk,
    number: u32,
) -> anyhow::Result<TrackHeader> {
    let mut track = TrackHeader {
        number,
        is_video: false,
        frame_duration: Duration::ZERO,
        indexes: Vec::new(),
    };

    let mut position = track_list.start + LIST_TYPE_LENGTH;
    let end = track_list.start.saturating_add(track_list.length);
    while position < end {
        let (name, chunk) = read_chunk_header(file, position).await?;
        match &name {
            b"strh" if chunk.length >= STREAM_HEADER_LENGTH => {
                let header = file.read_at(chunk.start, STREAM_HEADER_LENGTH).await?;
                track.is_video = header[..4] == *b"vids";
                // Its frames last this many units of time, of that many units a second
                let units = read_u32(&header[20..24]);
                let units_per_second = read_u32(&header[24..28]);
                track.frame_duration = frame_duration(units, units_per_second);
            }
            b"indx" => track.indexes = read_super_index(file, chunk).await?,
            _ => {}
        }
        position = next_chunk(chunk);
    }

    Ok(track)
}

/// Returns where each of the track's `OpenDML` indexes sits in the file, which its super index
/// points to, or nothing when the chunk holds another kind of index.
async fn read_super_index(file: &mut FileReader, chunk: Chunk) -> anyhow::Result<Vec<u64>> {
    let Some(entries) =
        read_index_entries(file, chunk, SUPER_INDEX_TYPE, SUPER_INDEX_ENTRY_LENGTH).await?
    else {
        return Ok(Vec::new());
    };

    let (entries, _) = entries.as_chunks::<SUPER_INDEX_ENTRY_LENGTH>();
    let indexes = entries
        .iter()
        .filter(|entry| read_u32(&entry[8..12]) > 0)
        .map(|entry| read_u64(&entry[..8]))
        .collect();
    Ok(indexes)
}

/// Returns the track's frames, as its `OpenDML` indexes list them, in the order they play.
async fn read_open_dml_indexes(
    file: &mut FileReader,
    track: &TrackHeader,
) -> anyhow::Result<Vec<Frame>> {
    let mut frames = Vec::new();
    for position in &track.indexes {
        let (_, chunk) = read_chunk_header(file, *position).await?;
        let Some(entries) =
            read_index_entries(file, chunk, CHUNK_INDEX_TYPE, OPEN_DML_ENTRY_LENGTH).await?
        else {
            continue;
        };

        let (entries, _) = entries.as_chunks::<OPEN_DML_ENTRY_LENGTH>();
        frames.extend(entries.iter().map(|entry| {
            // The length of a chunk carries the bit that says it holds no Keyframe
            let length = read_u32(&entry[4..8]);
            Frame {
                is_keyframe: length & OPEN_DML_NOT_A_KEYFRAME == 0,
                bytes: u64::from(length & !OPEN_DML_NOT_A_KEYFRAME),
            }
        }));
    }

    anyhow::ensure!(
        !frames.is_empty(),
        "the file's indexes hold none of its video"
    );
    Ok(frames)
}

/// Returns the entries of an `OpenDML` index, or None when it holds another kind than this one,
/// such as an index of the fields of each frame.
async fn read_index_entries(
    file: &mut FileReader,
    chunk: Chunk,
    index_type: u8,
    entry_length: usize,
) -> anyhow::Result<Option<Vec<u8>>> {
    if chunk.length < OPEN_DML_HEADER_LENGTH {
        return Ok(None);
    }

    let header = file.read_at(chunk.start, OPEN_DML_HEADER_LENGTH).await?;
    let holds_entries_of = usize::from(read_u16(&header[..2])) * size_of::<u32>();
    if header[3] != index_type || holds_entries_of != entry_length {
        return Ok(None);
    }

    let count = u64::from(read_u32(&header[4..8]));
    let entry_length = u64::try_from(entry_length).expect("an entry is a few bytes long");
    let length = count
        .saturating_mul(entry_length)
        .min(chunk.length - OPEN_DML_HEADER_LENGTH);
    anyhow::ensure!(length <= INDEX_MAX_LENGTH, "the file's index is too long");

    let entries = file
        .read_at(chunk.start + OPEN_DML_HEADER_LENGTH, length)
        .await?;
    Ok(Some(entries))
}

/// Returns the track's frames, as the file's `idx1` table lists them, in the order they play.
async fn read_idx1(
    file: &mut FileReader,
    idx1: Chunk,
    track_number: u32,
) -> anyhow::Result<Vec<Frame>> {
    anyhow::ensure!(
        idx1.length <= INDEX_MAX_LENGTH,
        "the file's index is too long"
    );
    let table = file.read_at(idx1.start, idx1.length).await?;

    let (entries, _) = table.as_chunks::<IDX1_ENTRY_LENGTH>();
    let frames: Vec<Frame> = entries
        .iter()
        .filter(|entry| chunk_track_number(&entry[..4]) == Some(track_number))
        .map(|entry| Frame {
            is_keyframe: read_u32(&entry[4..8]) & IDX1_KEYFRAME_FLAG != 0,
            bytes: u64::from(read_u32(&entry[12..16])),
        })
        .collect();

    anyhow::ensure!(
        !frames.is_empty(),
        "the file's index holds none of its video"
    );
    Ok(frames)
}

/// Returns the Keyframes the frames make: each one shows at its place among them, and holds the
/// bytes of the frames up to the next.
fn keyframes_of(frames: &[Frame], frame_duration: Duration) -> Vec<Keyframe> {
    let mut keyframes: Vec<Keyframe> = Vec::new();
    for (place, frame) in frames.iter().enumerate() {
        if frame.is_keyframe {
            keyframes.push(Keyframe {
                time: frame_duration.saturating_mul(u32::try_from(place).unwrap_or(u32::MAX)),
                bytes: 0,
            });
        }

        // The frames before the first Keyframe belong to no Keyframe: the Player can't cut there
        if let Some(keyframe) = keyframes.last_mut() {
            keyframe.bytes = keyframe.bytes.saturating_add(frame.bytes);
        }
    }
    keyframes
}

/// Returns what a chunk's header says: what it is, such as `idx1`, and where its content sits.
async fn read_chunk_header(
    file: &mut FileReader,
    position: u64,
) -> anyhow::Result<([u8; 4], Chunk)> {
    let header = file
        .read_at(position, CHUNK_HEADER_LENGTH)
        .await
        .context("the file ends in the middle of a chunk")?;

    let name: [u8; 4] = header[..4].try_into().expect("a header holds 8 bytes");
    let chunk = Chunk {
        start: position + CHUNK_HEADER_LENGTH,
        length: u64::from(read_u32(&header[4..8])),
    };
    Ok((name, chunk))
}

/// Returns the kind of list a `LIST` chunk holds, such as `hdrl`, or None for a chunk that isn't
/// a list.
async fn read_list_type(
    file: &mut FileReader,
    chunk: Chunk,
    name: &[u8; 4],
) -> anyhow::Result<Option<[u8; 4]>> {
    if name != b"LIST" || chunk.length < LIST_TYPE_LENGTH {
        return Ok(None);
    }

    let list_type = file.read_at(chunk.start, LIST_TYPE_LENGTH).await?;
    Ok(Some(list_type[..].try_into().expect("4 bytes were read")))
}

/// Returns where the chunk after this one starts: chunks sit on even places in the file.
fn next_chunk(chunk: Chunk) -> u64 {
    chunk
        .start
        .saturating_add(chunk.length)
        .saturating_add(chunk.length % 2)
}

/// Returns the track a chunk belongs to, from its name, such as 0 for `00dc`, or None for a name
/// that doesn't start with a track's number.
fn chunk_track_number(name: &[u8]) -> Option<u32> {
    let number = std::str::from_utf8(name.get(..2)?).ok()?;
    number.parse().ok()
}

/// Returns how long one frame of a track lasts, from the units its header counts in.
fn frame_duration(units: u32, units_per_second: u32) -> Duration {
    if units == 0 || units_per_second == 0 {
        return Duration::ZERO;
    }
    Duration::from_secs(u64::from(units)) / units_per_second
}

fn read_u16(bytes: &[u8]) -> u16 {
    u16::from_le_bytes(bytes.try_into().expect("2 bytes are read at a time"))
}

fn read_u32(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes.try_into().expect("4 bytes are read at a time"))
}

fn read_u64(bytes: &[u8]) -> u64 {
    u64::from_le_bytes(bytes.try_into().expect("8 bytes are read at a time"))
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

    /// A chunk: what it is, how long its content is, and the content, which ends on an even place
    fn chunk(name: [u8; 4], content: &[u8]) -> Vec<u8> {
        let mut bytes = name.to_vec();
        bytes.extend(u32::try_from(content.len()).unwrap().to_le_bytes());
        bytes.extend(content);
        if content.len() % 2 == 1 {
            bytes.push(0);
        }
        bytes
    }

    /// A `LIST` chunk of this kind, holding this content
    fn list(list_type: [u8; 4], content: &[u8]) -> Vec<u8> {
        let mut bytes = list_type.to_vec();
        bytes.extend(content);
        chunk(*b"LIST", &bytes)
    }

    /// The header of a video track whose frames last a tenth of a second
    fn video_track_header() -> Vec<u8> {
        let mut content = b"vids".to_vec();
        content.extend(b"XVID");
        content.extend([0; 12]);
        // One unit of time per frame, of ten units a second
        content.extend(1u32.to_le_bytes());
        content.extend(10u32.to_le_bytes());
        content.extend([0; 8]);
        chunk(*b"strh", &content)
    }

    /// An `OpenDML` index of the track's frames, each with its bytes and whether it holds a
    /// Keyframe
    fn chunk_index(frames: &[(bool, u32)]) -> Vec<u8> {
        let mut content = 2u16.to_le_bytes().to_vec();
        content.extend([0, CHUNK_INDEX_TYPE]);
        content.extend(u32::try_from(frames.len()).unwrap().to_le_bytes());
        content.extend(b"00dc");
        content.extend(0u64.to_le_bytes());
        content.extend(0u32.to_le_bytes());
        for (is_keyframe, bytes) in frames {
            content.extend(0u32.to_le_bytes());
            let length = if *is_keyframe {
                *bytes
            } else {
                bytes | OPEN_DML_NOT_A_KEYFRAME
            };
            content.extend(length.to_le_bytes());
        }
        chunk(*b"ix00", &content)
    }

    /// A super index pointing to the one index of the track's frames, which sits at this place in
    /// the file
    fn super_index(index: &[u8], position: u64) -> Vec<u8> {
        let mut content = 4u16.to_le_bytes().to_vec();
        content.extend([0, SUPER_INDEX_TYPE]);
        content.extend(1u32.to_le_bytes());
        content.extend(b"00dc");
        content.extend([0; 12]);
        content.extend(position.to_le_bytes());
        content.extend(u32::try_from(index.len()).unwrap().to_le_bytes());
        content.extend(0u32.to_le_bytes());
        chunk(*b"indx", &content)
    }

    /// Writes an AVI of over 1 GB, which indexes each track's frames as `OpenDML` describes rather
    /// than in one table, and returns it.
    fn open_dml_file(frames: &[(bool, u32)]) -> NamedTempFile {
        let index = chunk_index(frames);
        // The super index points to the index, which follows the file's header
        let mut track = video_track_header();
        track.extend(super_index(&index, 0));
        let header = list(*b"hdrl", &list(*b"strl", &track));
        let index_position = 12 + u64::try_from(header.len()).unwrap();

        let mut track = video_track_header();
        track.extend(super_index(&index, index_position));
        let header = list(*b"hdrl", &list(*b"strl", &track));

        let mut content = b"AVI ".to_vec();
        content.extend(&header);
        content.extend(&index);
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(b"RIFF").unwrap();
        file.write_all(&u32::try_from(content.len()).unwrap().to_le_bytes())
            .unwrap();
        file.write_all(&content).unwrap();
        file.flush().unwrap();
        file
    }

    #[tokio::test]
    async fn reads_what_the_frames_of_the_video_say_of_its_keyframes() {
        let folder = TempDir::new().unwrap();
        let path = test_videos::write(folder.path(), "video.avi", 4, &[]);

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
    async fn reads_the_indexes_of_a_file_over_a_gigabyte() {
        let frames = [(true, 1000), (false, 100), (false, 50), (true, 800)];
        let file = open_dml_file(&frames);

        let keyframes = read_keyframes(file.path(), ONLY_VIDEO_TRACK).await.unwrap();

        assert_eq!(
            keyframes,
            [
                Keyframe {
                    time: Duration::ZERO,
                    bytes: 1150,
                },
                Keyframe {
                    time: Duration::from_millis(300),
                    bytes: 800,
                },
            ]
        );
    }

    #[tokio::test]
    async fn fails_for_a_file_that_indexes_none_of_its_frames() {
        let header = list(*b"hdrl", &list(*b"strl", &video_track_header()));
        let mut content = b"AVI ".to_vec();
        content.extend(&header);
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(b"RIFF").unwrap();
        file.write_all(&u32::try_from(content.len()).unwrap().to_le_bytes())
            .unwrap();
        file.write_all(&content).unwrap();
        file.flush().unwrap();

        assert!(read_keyframes(file.path(), ONLY_VIDEO_TRACK).await.is_err());
    }
}
