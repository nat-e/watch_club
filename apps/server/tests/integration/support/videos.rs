//! Small videos that ffmpeg makes once per test run, which the tests of imports copy into their
//! folders: real ones, as imports read them with ffprobe.

use std::{
    fmt::Write,
    fs,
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

/// The same video in an MP4 in fragments, which indexes none of its Keyframes
static FRAGMENTED_MP4: LazyLock<PathBuf> = LazyLock::new(|| {
    make_with(
        "fragmented.mp4",
        2,
        &[],
        &["-movflags", "+frag_keyframe+empty_moov"],
    )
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

/// Returns the path of a video in an MP4 in fragments, which indexes none of its Keyframes, so no
/// Player could cut it.
pub fn fragmented_mp4() -> &'static Path {
    &FRAGMENTED_MP4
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
