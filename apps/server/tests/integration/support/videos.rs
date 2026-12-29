//! Small videos that ffmpeg makes once per test run, which the tests of imports copy into their
//! folders: real ones, as imports read them with ffprobe.

use std::{
    f64::consts::TAU,
    fmt::Write,
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    process::{self, Command},
    sync::LazyLock,
};

/// A video of 1 second, with a French Audio Track titled "Français VFQ"
static SHORT: LazyLock<PathBuf> = LazyLock::new(|| make("short.mkv", 1, &[]));

/// The same video, 2 seconds long, as a file replaced by another release of its Movie
static LONG: LazyLock<PathBuf> = LazyLock::new(|| make("long.mkv", 2, &[]));

/// The same video, 30 seconds long, with the subtitle streams `with_subtitles` describes
static WITH_SUBTITLES: LazyLock<PathBuf> =
    LazyLock::new(|| make("with-subtitles.mkv", 30, SUBTITLE_STREAMS));

/// The same video, 30 seconds long: long enough to hold several Keyframes, in a Matroska file,
/// which indexes them
static LONG_MKV: LazyLock<PathBuf> = LazyLock::new(|| make("long-video.mkv", 30, &[]));

/// The same video in an MP4, which indexes its Keyframes in its sample tables
static LONG_MP4: LazyLock<PathBuf> = LazyLock::new(|| make("long-video.mp4", 30, &[]));

/// The same video, longer than one ffmpeg run of 2 minutes, with AC-3 audio at 44.1 kHz: frames
/// of 1536 samples, which sit on no AAC frame grid, so two runs' audio only lines up when they
/// start it on one
static TWO_RUNS_AC3_MKV: LazyLock<PathBuf> = LazyLock::new(|| {
    // A Keyframe every 10 seconds, as its Media File's Keyframes say
    make_with("two-runs.mkv", 130, &[], &["-c:a", "ac3", "-g", "100"])
});

/// The same video, 30 seconds long, whose times start at 1000 seconds, as a file cut out of a
/// recording does, with a Keyframe a second
static STARTS_LATE_MKV: LazyLock<PathBuf> = LazyLock::new(|| {
    make_with(
        "starts-late.mkv",
        30,
        &[],
        // The last `-c:v` wins, so its video is H.264 with a Keyframe every 10 frames
        &["-c:v", "libx264", "-g", "10", "-output_ts_offset", "1000"],
    )
});

/// The same video, 30 seconds long, in an MP4 in fragments
static FRAGMENTED_MP4: LazyLock<PathBuf> = LazyLock::new(|| {
    make_with(
        "fragmented.mp4",
        30,
        &[],
        &["-movflags", "+frag_keyframe+empty_moov"],
    )
});

/// The same video in a Matroska file written as it's recorded, where nothing written can change
static RECORDED_MKV: LazyLock<PathBuf> =
    LazyLock::new(|| make_with("recorded.mkv", 30, &[], &["-live", "1"]));

/// `long_mkv` as its writer leaves it when it's stopped before the end
static UNFINISHED_MKV: LazyLock<PathBuf> =
    LazyLock::new(|| change("unfinished.mkv", long_mkv(), leave_unfinished));

/// The same video in an AVI whose index is made another chunk, which readers skip
static AVI_WITHOUT_IDX1: LazyLock<PathBuf> = LazyLock::new(|| {
    let with_idx1 = make("long-video.avi", 30, &[]);
    change("without-idx1.avi", &with_idx1, |bytes| {
        let index = find_last(bytes, b"idx1");
        bytes[index..][..4].copy_from_slice(b"JUNK");
    })
});

/// `two_sheets_mkv` with zeros in place of its last tenth, its index included
static ZEROED_END_MKV: LazyLock<PathBuf> = LazyLock::new(|| {
    change("zeroed-end.mkv", two_sheets_mkv(), |bytes| {
        let zeroed_from = bytes.len() / 10 * 9;
        bytes[zeroed_from..].fill(0);
    })
});

/// The same video in H.264, long enough for two sheets of Thumbnails, with a Keyframe every 5
/// seconds
static TWO_SHEETS_MKV: LazyLock<PathBuf> =
    LazyLock::new(|| make_with("two-sheets.mkv", 510, &[], &["-c:v", "libx264", "-g", "50"]));

/// The same video in HDR10
static HDR_MKV: LazyLock<PathBuf> = LazyLock::new(|| {
    let hdr10 = [
        ["-c:v", "libx265"],
        ["-pix_fmt", "yuv420p10le"],
        ["-color_primaries", "bt2020"],
        ["-color_trc", "smpte2084"],
        ["-colorspace", "bt2020nc"],
        ["-x265-params", "log-level=error"],
    ];
    make_with("hdr.mkv", 10, &[], hdr10.as_flattened())
});

/// The metadata and flags of the subtitle streams of `with_subtitles`, as ffmpeg's arguments
const SUBTITLE_STREAMS: &[&[&str]] = &[
    &[
        "-metadata:s:s:0",
        "language=eng",
        "-metadata:s:s:0",
        "title=English SDH",
    ],
    &[
        "-metadata:s:s:1",
        "language=fre",
        "-disposition:s:1",
        "forced",
    ],
    &[
        "-metadata:s:s:2",
        "language=eng",
        "-disposition:s:2",
        "forced",
    ],
    &[
        "-metadata:s:s:3",
        "language=eng",
        "-disposition:s:3",
        "forced",
        "-metadata:s:s:3",
        "NUMBER_OF_FRAMES-eng=1",
    ],
];

/// Returns the path of a 1-second video, with one Video Track of 64 × 48 pixels at 10 frames per
/// second, and one French Audio Track titled "Français VFQ".
pub fn short() -> &'static Path {
    &SHORT
}

/// Returns the path of the same video, 2 seconds long.
pub fn long() -> &'static Path {
    &LONG
}

/// Returns the path of the same video, 30 seconds long, with four subtitle streams of one line
/// each: English titled "English SDH", French flagged forced, English flagged forced, and English
/// flagged forced that mkvmerge's statistics say has 1 line.
pub fn with_subtitles() -> &'static Path {
    &WITH_SUBTITLES
}

/// Returns the path of the same video, 30 seconds long, in a Matroska file, which indexes its
/// Keyframes.
pub fn long_mkv() -> &'static Path {
    &LONG_MKV
}

/// Returns the path of the same video, in an MP4, which indexes its Keyframes in its sample
/// tables.
pub fn long_mp4() -> &'static Path {
    &LONG_MP4
}

/// Returns the path of the same video, 30 seconds long, in an MP4 in fragments, which keeps its
/// frames' places there, and so has no index.
pub fn fragmented_mp4() -> &'static Path {
    &FRAGMENTED_MP4
}

/// Returns the path of the same video, 30 seconds long, in a recorded MKV, which has no index.
pub fn recorded_mkv() -> &'static Path {
    &RECORDED_MKV
}

/// Returns the path of the same video, 30 seconds long, in an MKV never finished: nothing points to
/// its index, and it states no duration either.
pub fn unfinished_mkv() -> &'static Path {
    &UNFINISHED_MKV
}

/// Returns the path of the same video, 30 seconds long, in an AVI without its `idx1`, its index.
pub fn avi_without_idx1() -> &'static Path {
    &AVI_WITHOUT_IDX1
}

/// Returns the paths of the videos above, of 30 seconds, whose index can't be read.
pub fn without_index() -> [&'static Path; 4] {
    [
        fragmented_mp4(),
        recorded_mkv(),
        unfinished_mkv(),
        avi_without_idx1(),
    ]
}

/// Returns the path of `two_sheets_mkv` as a damaged disk leaves it: its last tenth is zeros. It
/// states 510 seconds, and its frames stop sooner.
pub fn zeroed_end_mkv() -> &'static Path {
    &ZEROED_END_MKV
}

/// Returns the path of the same video, 130 seconds long, with a Keyframe every 10 seconds and
/// AC-3 audio at 44.1 kHz: long enough for two ffmpeg runs, in audio frames that fall on no AAC
/// frame grid of their own.
pub fn two_runs_ac3_mkv() -> &'static Path {
    &TWO_RUNS_AC3_MKV
}

/// Returns the path of the same video, 30 seconds long, whose times start at 1000 seconds, as a
/// file cut out of a recording with `-copyts` does, with a Keyframe a second.
pub fn starts_late_mkv() -> &'static Path {
    &STARTS_LATE_MKV
}

/// Returns the path of the same video in H.264, 510 seconds long, with a Keyframe every 5 seconds:
/// 102 Thumbnails, which need two sheets.
pub fn two_sheets_mkv() -> &'static Path {
    &TWO_SHEETS_MKV
}

/// Returns the path of the same video in HDR10, 10 seconds long.
pub fn hdr_mkv() -> &'static Path {
    &HDR_MKV
}

/// What a video that `write_scored` makes holds, for the tests of Markers.
#[derive(Default)]
pub struct Score<'a> {
    /// The melodies its audio plays in turn, each with its length in seconds. The same number is the
    /// same melody, and 0 is silence. The video lasts as long as its audio, or 2 minutes without any
    pub melodies: &'a [(u32, u32)],
    /// How long after the video its audio starts, in seconds
    pub audio_delay: u32,
    /// The titles of its chapters, each with its start and end in seconds
    pub chapters: &'a [(&'a str, u32, u32)],
}

/// Writes a small Matroska video at the path, which plays this score.
pub fn write_scored(path: &Path, score: &Score) {
    const SAMPLE_RATE: u32 = 11_025;
    let folder = tempfile::tempdir().unwrap();

    let samples: Vec<u8> = score
        .melodies
        .iter()
        .flat_map(|&(melody, seconds)| {
            (0..seconds * SAMPLE_RATE).map(move |sample| {
                let time = f64::from(sample) / f64::from(SAMPLE_RATE);
                // Below half of the loudest, which leaves the encoder some room
                #[expect(clippy::cast_possible_truncation)]
                let sample = (note_frequency(melody, sample / (SAMPLE_RATE / 4))
                    .map_or(0.0, |frequency| (TAU * frequency * time).sin())
                    * 15_000.0) as i16;
                sample
            })
        })
        .flat_map(i16::to_le_bytes)
        .collect();
    let audio = folder.path().join("audio.raw");
    fs::write(&audio, samples).unwrap();

    let mut metadata = ";FFMETADATA1\n".to_owned();
    for (title, start, end) in score.chapters {
        writeln!(
            metadata,
            "[CHAPTER]\nTIMEBASE=1/1\nSTART={start}\nEND={end}\ntitle={title}"
        )
        .unwrap();
    }
    let chapters = folder.path().join("chapters.txt");
    fs::write(&chapters, metadata).unwrap();

    let audio_seconds: u32 = score.melodies.iter().map(|(_, seconds)| seconds).sum();
    let seconds = if audio_seconds == 0 {
        120
    } else {
        audio_seconds + score.audio_delay
    };
    let mut command = Command::new("ffmpeg");
    command
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
        ])
        .arg(format!("testsrc2=size=64x48:rate=2:duration={seconds}"))
        .args(["-f", "ffmetadata", "-i"])
        .arg(&chapters);
    if audio_seconds > 0 {
        command
            .args(["-f", "s16le", "-ar", &SAMPLE_RATE.to_string(), "-ac", "1"])
            .arg("-i")
            .arg(&audio)
            .args(["-map", "2:a", "-c:a", "aac", "-af"])
            .arg(format!("asetpts=PTS+{}/TB", score.audio_delay));
    }
    let output = command
        .args([
            "-map",
            "0:v",
            "-c:v",
            "mpeg4",
            "-g",
            "10",
            "-map_chapters",
            "1",
        ])
        .arg(path)
        .output()
        .expect("ffmpeg runs, as mise installs it");
    assert!(
        output.status.success(),
        "ffmpeg failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Returns the frequency of a note of the melody, which seems random, or None for silence.
fn note_frequency(melody: u32, note: u32) -> Option<f64> {
    if melody == 0 {
        return None;
    }
    let mut hash = (u64::from(melody) << 32) | u64::from(note);
    hash = (hash ^ (hash >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    hash = (hash ^ (hash >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    let semitones = u32::try_from((hash ^ (hash >> 31)) % 36).unwrap();
    Some(110.0 * (f64::from(semitones) / 12.0).exp2())
}

/// Replaces the file with a pipe that says nothing, so that a program goes on reading it until the
/// file returned, which holds the pipe open, is dropped.
pub fn replace_with_silent_pipe(path: &Path) -> File {
    fs::remove_file(path).unwrap();
    assert!(Command::new("mkfifo").arg(path).status().unwrap().success());
    OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .unwrap()
}

/// Returns whether a process has this text in its command, which holds no regex.
pub fn is_in_a_running_command(text: &str) -> bool {
    Command::new("pgrep")
        .args(["-f", text])
        .output()
        .unwrap()
        .status
        .success()
}

/// Returns an SRT subtitle file's text, with this number of lines, one a second.
pub fn subtitles(lines: u32) -> String {
    let mut text = String::new();
    for line in 0..lines {
        let (number, minutes, seconds) = (line + 1, line / 60, line % 60);
        let start = format!("00:{minutes:02}:{seconds:02},000");
        let end = format!("00:{minutes:02}:{seconds:02},500");
        writeln!(text, "{number}\n{start} --> {end}\nLine {number}\n").unwrap();
    }
    text
}

/// Makes a Matroska file what its writer leaves when it's stopped before the end: nothing points to
/// the elements, and the Segment's length and duration are 0.
fn leave_unfinished(bytes: &mut [u8]) {
    let segment = find(bytes, &[0x18, 0x53, 0x80, 0x67]);
    // The length follows, on 8 bytes, whose first only says so
    bytes[segment + 5..][..7].fill(0);

    // The SeekHead, whose length ffmpeg writes on one byte, becomes a Void
    let seek_head = find(bytes, &[0x11, 0x4D, 0x9B, 0x74]);
    let content_length = bytes[seek_head + 4] & 0x7F;
    bytes[seek_head..][..2].copy_from_slice(&[0xEC, 0x80 | (content_length + 3)]);

    // The duration follows its ID and its length, on 8 bytes
    let duration = find(bytes, &[0x44, 0x89, 0x88]);
    bytes[duration + 3..][..8].fill(0);
}

/// Returns where these bytes first are in the file.
fn find(file: &[u8], bytes: &[u8]) -> usize {
    file.windows(bytes.len())
        .position(|window| window == bytes)
        .unwrap()
}

/// Returns where these bytes last are in the file.
fn find_last(file: &[u8], bytes: &[u8]) -> usize {
    file.windows(bytes.len())
        .rposition(|window| window == bytes)
        .unwrap()
}

/// Writes a copy of the video with its bytes changed, beside the others, and returns its path.
fn change(name: &str, video: &Path, change_bytes: impl FnOnce(&mut [u8])) -> PathBuf {
    let mut bytes = fs::read(video).unwrap();
    change_bytes(&mut bytes);

    let path = video.with_file_name(name);
    let partial = video.with_file_name(format!("{}.{name}", process::id()));
    fs::write(&partial, bytes).unwrap();
    fs::rename(&partial, &path).unwrap();
    path
}

/// Makes the video with ffmpeg, with its built-in encoders and these subtitle streams, of one
/// line each, and returns its path, in the folder Cargo keeps for the tests' files, which each run
/// writes again.
fn make(name: &str, seconds: u32, subtitle_streams: &[&[&str]]) -> PathBuf {
    make_with(name, seconds, subtitle_streams, &[])
}

/// Makes the video as `make` does, with these arguments for ffmpeg's output, such as the flags
/// that write it in fragments.
fn make_with(
    name: &str,
    seconds: u32,
    subtitle_streams: &[&[&str]],
    output_args: &[&str],
) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("videos");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join(name);
    // Written aside, then moved, so that two test runs at once don't read a half-written video
    let partial = folder.join(format!("{}.{name}", process::id()));
    let subtitle_file = folder.join(format!("{}.{name}.srt", process::id()));
    fs::write(&subtitle_file, subtitles(1)).unwrap();

    let mut command = Command::new("ffmpeg");
    command
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(["-f", "lavfi", "-i"])
        .arg(format!("testsrc2=size=64x48:rate=10:duration={seconds}"))
        .args(["-f", "lavfi", "-i"])
        .arg(format!("sine=frequency=440:duration={seconds}"))
        .arg("-i")
        .arg(&subtitle_file)
        .args(["-map", "0:v", "-map", "1:a", "-c:v", "mpeg4", "-c:a", "aac"])
        .args([
            "-metadata:s:a:0",
            "language=fre",
            "-metadata:s:a:0",
            "title=Français VFQ",
        ]);
    for stream in subtitle_streams {
        command.args(["-map", "2:s"]).args(*stream);
    }
    let output = command
        .args(["-c:s", "srt"])
        .args(output_args)
        .arg(&partial)
        .output()
        .expect("ffmpeg runs, as mise installs it");
    fs::remove_file(&subtitle_file).unwrap();
    assert!(
        output.status.success(),
        "ffmpeg failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    fs::rename(&partial, &path).unwrap();
    path
}
