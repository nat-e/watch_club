//! The Thumbnails of the Library's videos: small pictures of their moments, one every 5 seconds,
//! which the seek bars show. ffmpeg makes them from a video's Keyframes ahead of playing, in sheets
//! of 10 × 10.
//!
//! The data folder is the state. A video has its Thumbnails when its folder is there, so a new
//! video, a changed file and a lost folder are the same case: a folder to make.
//!
//! ```text
//! {DATA_DIR}/thumbnails/
//! ├── making/                                          what ffmpeg is writing
//! └── v{format}/{media_file}-{size}-{modified_at}/     0.webp, 1.webp…, moved here once all made
//! ```
//!
//! An empty folder marks a video that ffmpeg couldn't read, which the server tries again after a
//! day.

use std::{
    collections::HashSet,
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};

use anyhow::Context;
use tokio::{
    process::Command,
    time::{self, Instant},
};
use tokio_util::sync::CancellationToken;
use tracing::Level;
use uuid::{Uuid, fmt::Hyphenated};

use super::{
    StreamError, StreamFile,
    runs::{last_error_lines, read_if_present},
};
use crate::{
    db::Pool,
    domain::library::{
        media_files::{self, MediaFileId, SavedVideo, VideoVersion},
        tracks::VideoTrack,
    },
};

/// How the Thumbnails are made, which goes up whenever that changes, so that they're all made again
const FORMAT_VERSION: u32 = 1;

/// The stretch of the video each Thumbnail stands for
const INTERVAL: Duration = Duration::from_secs(5);

/// The Thumbnails in a row of a sheet, and its rows
const COLUMNS: u32 = 10;
const ROWS: u32 = 10;

/// The longest side of a Thumbnail, in pixels
const LONGEST_SIDE: f64 = 320.0;

/// How long a run goes on starting videos. With `READ_TIMEOUT`, it stays under the hour a job gets
const RUN_DURATION: Duration = Duration::from_mins(25);

/// How long ffmpeg has to read a video
const READ_TIMEOUT: Duration = Duration::from_mins(30);

/// How long a video that ffmpeg couldn't read waits before the server tries it again
const RETRY_AFTER: Duration = Duration::from_hours(24);

/// The folder that ffmpeg writes a video's sheets in, until they're all made
const MAKING_FOLDER: &str = "making";

/// What the name of a sheet ends with
const SHEET_SUFFIX: &str = ".webp";

/// The Thumbnails of the Library's videos, which it makes and keeps in the data folder.
#[derive(Clone, Debug)]
pub struct Thumbnails {
    /// Everything it writes and deletes is in there, `{DATA_DIR}/thumbnails`
    folder: Arc<Path>,
    shutdown: CancellationToken,
}

/// How a Media File's Thumbnails are laid out: in sheets of `columns` × `rows`, in reading order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThumbnailLayout {
    pub sheet_count: usize,
    /// The stretch of the video each Thumbnail stands for
    pub interval: Duration,
    pub columns: u32,
    pub rows: u32,
    /// Of one Thumbnail, in pixels
    pub width: u32,
    pub height: u32,
}

/// How making a video's Thumbnails ended.
#[derive(Debug)]
enum Outcome {
    Made,
    /// The file doesn't open, as when a NAS is offline: the next run tries it again
    FileNotOpened(io::Error),
    /// The file opens, but ffmpeg couldn't read it, with why
    Unreadable(String),
    /// The server is stopping
    Stopped,
}

impl Thumbnails {
    /// The Thumbnails kept in this data folder, which it doesn't touch until `make_missing` runs.
    /// Its runs end when `shutdown` is cancelled.
    pub fn in_data_folder(data_folder: &Path, shutdown: CancellationToken) -> Self {
        Self {
            folder: data_folder.join("thumbnails").into(),
            shutdown,
        }
    }

    /// Makes the Thumbnails of the videos without any, newest first, and deletes those of no video.
    ///
    /// It stops starting videos after 25 minutes, and leaves the rest to the next run. Two runs
    /// can't share a data folder at once.
    pub async fn make_missing(&self, db: &Pool) -> anyhow::Result<()> {
        let started_at = Instant::now();
        let versions = media_files::list_video_versions(db).await?;
        let versions_to_make = self.delete_stale_and_list_missing(versions).await?;

        let mut made_count = 0_usize;
        let mut not_opened: Vec<io::Error> = Vec::new();
        for version in versions_to_make {
            if self.shutdown.is_cancelled() || started_at.elapsed() >= RUN_DURATION {
                break;
            }
            // Read again, as an import can change or remove it during a run
            let Some(video) = media_files::get_video(db, version.media_file_id).await? else {
                continue;
            };

            match self.make(&video).await? {
                Outcome::Made => made_count += 1,
                Outcome::FileNotOpened(error) => not_opened.push(error),
                Outcome::Unreadable(reason) => tracing::event!(
                    name: "playback.thumbnails.failed",
                    Level::WARN,
                    media_file.id = %version.media_file_id,
                    exception.message = %reason,
                    "ffmpeg couldn't read a video to make its Thumbnails, which waits a day",
                ),
                Outcome::Stopped => break,
            }
        }

        // One log for them all: an offline NAS would otherwise fill the logs every 5 minutes
        if let Some(error) = not_opened.first() {
            tracing::event!(
                name: "playback.thumbnails.files_not_opened",
                Level::WARN,
                playback.thumbnails.video_count = not_opened.len(),
                exception.message = %error,
                "couldn't open videos to make their Thumbnails, which the next run tries again",
            );
        }
        if made_count > 0 {
            tracing::event!(
                name: "playback.thumbnails.made",
                Level::INFO,
                playback.thumbnails.video_count = made_count,
                "made the Thumbnails of videos",
            );
        }
        Ok(())
    }

    /// Returns how the Media File's Thumbnails are laid out, or None until they're made.
    #[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
    pub async fn get_layout(
        &self,
        db: &Pool,
        media_file_id: MediaFileId,
    ) -> Result<Option<ThumbnailLayout>, StreamError> {
        let video = media_files::get_video(db, media_file_id)
            .await?
            .ok_or(StreamError::NotFound)?;
        let sheet_count = count_sheets(&self.folder_of(&video.version)).await?;
        if sheet_count == 0 {
            return Ok(None);
        }

        let (width, height) = thumbnail_size(&video.video_track.track);
        Ok(Some(ThumbnailLayout {
            sheet_count,
            interval: INTERVAL,
            columns: COLUMNS,
            rows: ROWS,
            width,
            height,
        }))
    }

    /// Returns one sheet of the Media File's Thumbnails, by its number from 0.
    #[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
    pub async fn get_sheet(
        &self,
        db: &Pool,
        media_file_id: MediaFileId,
        sheet: usize,
    ) -> Result<StreamFile, StreamError> {
        let version = media_files::get_video_version(db, media_file_id)
            .await?
            .ok_or(StreamError::NotFound)?;
        let path = self
            .folder_of(&version)
            .join(format!("{sheet}{SHEET_SUFFIX}"));
        let bytes = read_if_present(&path).await?.ok_or(StreamError::NotFound)?;

        Ok(StreamFile {
            bytes,
            content_type: "image/webp",
        })
    }

    /// Makes the video's Thumbnails, and marks it when ffmpeg can't read it. It only fails when the
    /// data folder does.
    #[tracing::instrument(
        name = "playback.thumbnails.make",
        skip_all,
        fields(media_file.id = %video.version.media_file_id),
    )]
    async fn make(&self, video: &SavedVideo) -> anyhow::Result<Outcome> {
        if let Err(error) = tokio::fs::File::open(&video.path).await {
            return Ok(Outcome::FileNotOpened(error));
        }

        // Not there yet: the run started by deleting it, and each video moves or deletes its own
        let making_folder = self.folder.join(MAKING_FOLDER);
        create_folder(&making_folder).await?;
        let mut outcome = self.write_sheets(video, &making_folder).await?;

        // The disk can go offline while ffmpeg reads, which says nothing of the file
        if matches!(outcome, Outcome::Unreadable(_))
            && let Err(error) = tokio::fs::File::open(&video.path).await
        {
            outcome = Outcome::FileNotOpened(error);
        }

        let folder = self.folder_of(&video.version);
        match &outcome {
            Outcome::Made => {
                create_folder(&self.format_folder()).await?;
                move_folder(making_folder, folder).await?;
            }
            Outcome::Unreadable(_) => {
                delete_folder(&making_folder).await?;
                create_folder(&folder).await?;
            }
            Outcome::FileNotOpened(_) | Outcome::Stopped => delete_folder(&making_folder).await?,
        }
        Ok(outcome)
    }

    /// Runs ffmpeg on the video, which writes its sheets in the folder.
    async fn write_sheets(&self, video: &SavedVideo, folder: &Path) -> anyhow::Result<Outcome> {
        // At the lowest priority, so that the server and its streams go first
        let mut ffmpeg = Command::new("nice")
            .args(["-n", "19", "ffmpeg"])
            .args(ffmpeg_arguments(video))
            // It writes its sheets there. Given in its arguments, a `%` in the path would count as
            // part of the sheets' names
            .current_dir(folder)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            // When the job times out
            .kill_on_drop(true)
            .spawn()
            .context("failed to start ffmpeg")?;
        let errors = ffmpeg.stderr.take().expect("ffmpeg's errors are a pipe");
        let errors = tokio::spawn(last_error_lines(errors));

        let status = tokio::select! {
            status = ffmpeg.wait() => status.context("failed to wait for ffmpeg")?,
            () = time::sleep(READ_TIMEOUT) => {
                ffmpeg.kill().await.context("failed to stop ffmpeg")?;
                return Ok(Outcome::Unreadable("ffmpeg took over 30 minutes".to_owned()));
            }
            () = self.shutdown.cancelled() => {
                ffmpeg.kill().await.context("failed to stop ffmpeg")?;
                return Ok(Outcome::Stopped);
            }
        };

        // ffmpeg also succeeds when it finds no Keyframe to decode, and writes nothing
        let has_every_sheet = count_sheets(folder).await? == sheet_count(video.duration);
        if status.success() && has_every_sheet {
            return Ok(Outcome::Made);
        }
        let errors = errors.await.unwrap_or_default();
        Ok(Outcome::Unreadable(format!("ffmpeg {status}: {errors}")))
    }

    /// Deletes what a killed run was making, the folders of older formats, those of no version in the
    /// list, and the marks older than a day. Returns the versions left without a folder, whose
    /// Thumbnails are to make, in the same order.
    async fn delete_stale_and_list_missing(
        &self,
        versions: Vec<VideoVersion>,
    ) -> anyhow::Result<Vec<VideoVersion>> {
        let folder = Arc::clone(&self.folder);
        let format_folder = self.format_folder();
        // Reading and deleting many folders is disk work, which would hold up the runtime
        tokio::task::spawn_blocking(move || {
            let delete = |path: &Path| {
                fs::remove_dir_all(path)
                    .with_context(|| format!("failed to delete {}", path.display()))
            };

            for name in subfolder_names(&folder)? {
                if name == MAKING_FOLDER || is_older_format(&name) {
                    delete(&folder.join(name))?;
                }
            }

            let current_names: HashSet<String> = versions.iter().map(folder_name).collect();
            let mut kept_names = HashSet::new();
            for name in subfolder_names(&format_folder)? {
                let path = format_folder.join(&name);
                if current_names.contains(&name) && !is_expired_mark(&path)? {
                    kept_names.insert(name);
                } else if is_video_folder(&name) {
                    delete(&path)?;
                }
            }

            Ok(versions
                .into_iter()
                .filter(|version| !kept_names.contains(&folder_name(version)))
                .collect())
        })
        .await
        .context("the cleanup of the Thumbnails panicked")?
    }

    /// Returns the folder that holds every video's Thumbnails made in this format.
    fn format_folder(&self) -> PathBuf {
        self.folder.join(format!("v{FORMAT_VERSION}"))
    }

    /// Returns the folder of the Thumbnails of this version of a video.
    fn folder_of(&self, version: &VideoVersion) -> PathBuf {
        self.format_folder().join(folder_name(version))
    }
}

/// Returns the name of the folder of this version of a video.
fn folder_name(version: &VideoVersion) -> String {
    format!(
        "{}-{}-{}",
        version.media_file_id,
        version.size,
        version.modified_at.as_microsecond(),
    )
}

/// Returns whether a folder of this name holds a video's Thumbnails, rather than something the host
/// or their NAS put there, which the server leaves alone.
fn is_video_folder(name: &str) -> bool {
    name.split_at_checked(Hyphenated::LENGTH)
        .is_some_and(|(id, version)| Uuid::try_parse(id).is_ok() && version.starts_with('-'))
}

/// Returns whether a folder of this name holds the Thumbnails of an older format, such as `v1`.
fn is_older_format(name: &str) -> bool {
    name.strip_prefix('v')
        .and_then(|version| version.parse::<u32>().ok())
        .is_some_and(|version| version < FORMAT_VERSION)
}

/// Returns whether the folder marks a video that ffmpeg couldn't read over a day ago.
fn is_expired_mark(folder: &Path) -> anyhow::Result<bool> {
    let read = || -> io::Result<bool> {
        let has_sheets = fs::read_dir(folder)?.next().transpose()?.is_some();
        if has_sheets {
            return Ok(false);
        }
        let marked_at = fs::metadata(folder)?.modified()?;
        Ok(marked_at.elapsed().is_ok_and(|age| age > RETRY_AFTER))
    };
    read().with_context(|| format!("failed to read {}", folder.display()))
}

/// Returns the names of the folders in this one: none when it isn't there yet.
fn subfolder_names(folder: &Path) -> anyhow::Result<Vec<String>> {
    let read = || -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            // A symlink isn't one, so nothing outside the data folder is ever deleted
            if entry.file_type()?.is_dir()
                && let Ok(name) = entry.file_name().into_string()
            {
                names.push(name);
            }
        }
        Ok(names)
    };
    match read() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        names => names.with_context(|| format!("failed to read {}", folder.display())),
    }
}

/// Returns the number of sheets in the folder: none when it isn't there.
async fn count_sheets(folder: &Path) -> anyhow::Result<usize> {
    let read = async || -> io::Result<usize> {
        let mut entries = tokio::fs::read_dir(folder).await?;
        let mut count = 0;
        while let Some(entry) = entries.next_entry().await? {
            if entry
                .file_name()
                .as_encoded_bytes()
                .ends_with(SHEET_SUFFIX.as_bytes())
            {
                count += 1;
            }
        }
        Ok(count)
    };
    match read().await {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(0),
        count => count.with_context(|| format!("failed to read {}", folder.display())),
    }
}

async fn create_folder(folder: &Path) -> anyhow::Result<()> {
    tokio::fs::create_dir_all(folder)
        .await
        .with_context(|| format!("failed to make {}", folder.display()))
}

/// Deletes the folder and what it holds, if it's there.
async fn delete_folder(folder: &Path) -> anyhow::Result<()> {
    match tokio::fs::remove_dir_all(folder).await {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result.with_context(|| format!("failed to delete {}", folder.display())),
    }
}

/// Moves a folder of finished sheets, once the disk holds all of them: a power cut would otherwise
/// leave empty sheets that nothing makes again.
async fn move_folder(from: PathBuf, to: PathBuf) -> anyhow::Result<()> {
    tokio::task::spawn_blocking(move || {
        for entry in fs::read_dir(&from)? {
            fs::File::open(entry?.path())?.sync_all()?;
        }
        fs::rename(&from, &to)
    })
    .await
    .context("moving Thumbnails panicked")?
    .context("failed to move finished Thumbnails to their folder")
}

/// Returns the number of sheets a video of this duration needs.
fn sheet_count(duration: Duration) -> usize {
    let thumbnail_count = duration.as_millis().div_ceil(INTERVAL.as_millis());
    let sheet_count = thumbnail_count.div_ceil(u128::from(COLUMNS * ROWS)).max(1);
    usize::try_from(sheet_count).unwrap_or(usize::MAX)
}

/// Returns the width and height of the video's Thumbnails: its shape, with a longest side of 320
/// pixels, and even sizes, which its colors need.
fn thumbnail_size(track: &VideoTrack) -> (u32, u32) {
    let (width, height) = (f64::from(track.width), f64::from(track.height));
    let scale = LONGEST_SIDE / width.max(height);
    // At most `LONGEST_SIDE`
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let to_even = |side: f64| ((side * scale / 2.0).round() as u32 * 2).max(2);
    (to_even(width), to_even(height))
}

/// Returns ffmpeg's arguments to write the video's sheets in its working folder. They carry the
/// path as the filesystem holds it, so that a name no text can hold still opens.
fn ffmpeg_arguments(video: &SavedVideo) -> Vec<OsString> {
    let track = &video.video_track.track;
    let (width, height) = thumbnail_size(track);
    let filters = [
        // Also turns HDR colors into SDR
        format!(
            "scale={width}:{height}:out_primaries=bt709:out_transfer=bt709\
            :out_color_matrix=bt709:out_range=tv"
        ),
        "setsar=1".to_owned(),
        "format=yuv420p".to_owned(),
        // The Keyframe nearest to each moment, from the video's beginning. Without `eof_action`, a
        // video whose Keyframes are all in its first seconds has none
        format!("fps=1/{}:start_time=0:eof_action=pass", INTERVAL.as_secs()),
        // Repeats the last Keyframe, so that the last sheet is full
        "tpad=stop=-1:stop_mode=clone".to_owned(),
        format!("tile={COLUMNS}x{ROWS}"),
    ]
    .join(",");

    let mut arguments: Vec<OsString> = Vec::new();
    arguments.extend(["-nostdin", "-hide_banner", "-loglevel", "error"].map(OsString::from));
    arguments.extend(["-skip_frame", "nokey", "-i"].map(OsString::from));
    arguments.push(video.path.clone().into_os_string());
    arguments.push("-map".into());
    arguments.push(format!("0:{}", track.stream_index).into());
    arguments.push("-vf".into());
    arguments.push(filters.into());
    arguments.push("-frames:v".into());
    arguments.push(sheet_count(video.duration).to_string().into());
    arguments.extend(["-start_number", "0"].map(OsString::from));
    arguments.extend(["-c:v", "libwebp", "-quality", "75"].map(OsString::from));
    arguments.push(format!("%d{SHEET_SUFFIX}").into());
    arguments
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(width: i32, height: i32) -> VideoTrack {
        VideoTrack {
            stream_index: 0,
            codec: "h264".to_owned(),
            profile: None,
            level: None,
            width,
            height,
            frame_rate: None,
            bit_rate: None,
            bit_depth: None,
            hdr_format: None,
            is_default: true,
        }
    }

    #[test]
    fn fits_thumbnails_in_320_pixels_in_the_videos_shape() {
        assert_eq!(thumbnail_size(&track(1920, 1080)), (320, 180));
        assert_eq!(thumbnail_size(&track(3840, 1600)), (320, 134));
        assert_eq!(thumbnail_size(&track(1080, 1920)), (180, 320));
        assert_eq!(thumbnail_size(&track(64, 48)), (320, 240));
        assert_eq!(thumbnail_size(&track(4000, 2)), (320, 2));
    }

    #[test]
    fn counts_the_sheets_a_video_needs() {
        assert_eq!(sheet_count(Duration::from_millis(1)), 1);
        assert_eq!(sheet_count(Duration::from_secs(500)), 1);
        assert_eq!(sheet_count(Duration::from_millis(500_001)), 2);
        assert_eq!(sheet_count(Duration::from_hours(2)), 15);
    }

    #[test]
    fn only_takes_its_own_folders_for_a_videos() {
        let version = VideoVersion {
            media_file_id: MediaFileId::from_bytes([1; 16]),
            size: 12,
            // Before 1970, as some apps set it
            modified_at: jiff::Timestamp::from_microsecond(-5).unwrap(),
        };

        assert!(is_video_folder(&folder_name(&version)));
        for name in [
            "",
            "@eaDir",
            "lost+found",
            "01010101-0101-0101-0101-010101010101",
        ] {
            assert!(!is_video_folder(name), "{name}");
        }
    }

    #[test]
    fn only_takes_formats_before_its_own_for_older_ones() {
        assert!(is_older_format("v0"));
        for name in [&format!("v{FORMAT_VERSION}"), "v99", "making", "videos"] {
            assert!(!is_older_format(name), "{name}");
        }
    }
}
