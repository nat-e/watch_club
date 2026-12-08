//! Small videos that ffmpeg makes once per test run, which the tests of imports copy into their
//! folders: real ones, as imports read them with ffprobe.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{self, Command},
    sync::LazyLock,
};

/// A video of 1 second, with a French Audio Track titled "Français VFQ"
static SHORT: LazyLock<PathBuf> = LazyLock::new(|| make("short.mkv", 1));

/// The same video, 2 seconds long, as a file replaced by another release of its Movie
static LONG: LazyLock<PathBuf> = LazyLock::new(|| make("long.mkv", 2));

/// Returns the path of a 1-second video, with one Video Track of 64 × 48 pixels at 10 frames per
/// second, and one French Audio Track titled "Français VFQ".
pub fn short() -> &'static Path {
    &SHORT
}

/// Returns the path of the same video, 2 seconds long.
pub fn long() -> &'static Path {
    &LONG
}

/// Makes the video with ffmpeg, with its built-in encoders, and returns its path, in the folder
/// Cargo keeps for the tests' files, which each run writes again.
fn make(name: &str, seconds: u32) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("videos");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join(name);
    // Written aside, then moved, so that two test runs at once don't read a half-written video
    let partial = folder.join(format!("{}.{name}", process::id()));
    let output = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(["-f", "lavfi", "-i"])
        .arg(format!("testsrc2=size=64x48:rate=10:duration={seconds}"))
        .args(["-f", "lavfi", "-i"])
        .arg(format!("sine=frequency=440:duration={seconds}"))
        .args(["-map", "0:v", "-map", "1:a", "-c:v", "mpeg4", "-c:a", "aac"])
        .args([
            "-metadata:s:a:0",
            "language=fre",
            "-metadata:s:a:0",
            "title=Français VFQ",
        ])
        .arg(&partial)
        .output()
        .expect("ffmpeg runs, as mise installs it");
    assert!(
        output.status.success(),
        "ffmpeg failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    fs::rename(&partial, &path).unwrap();
    path
}
