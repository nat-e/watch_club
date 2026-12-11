//! The ffmpeg runs that make a stream's segments: each one makes about 2 minutes of one stream,
//! starting one segment before the one a player asked for, and the server moves every segment it
//! finishes into the stream's folder.
//!
//! A run starts early and throws its first segment away, so that the decoder and the audio encoder
//! get what came before: the segments it keeps then hold the same frames, at the same times, as a
//! run that started anywhere else. Their playlists make this work: every run cuts the video on the
//! same Keyframes, and every run of an Audio Track starts its audio on the same AAC frame grid.
//!
//! A subtitle run makes one segment instead, which the `subtitles` module writes: text keeps no
//! state from one segment to the next.

mod subtitles;

use std::{
    collections::VecDeque,
    ffi::OsString,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use anyhow::Context;
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::{Child, Command},
    sync::watch,
    time,
};
use tokio_util::sync::CancellationToken;
use tracing::{Instrument, Level};

use super::{
    audio,
    observability::{self, StreamKind},
    qualities::EncodedVideo,
    segments::Segments,
    stream_path::{self, SegmentFormat},
};
use crate::domain::library::media_files::MediaFileId;

/// How long a run can make nothing before the server kills it: less than the 30 seconds players
/// hold ahead, so that a stuck run costs one short wait
const SILENCE_TIMEOUT: Duration = Duration::from_secs(20);

/// The lines of ffmpeg's errors a failed run logs
const ERROR_LINES: usize = 10;

/// How the segments are made, which goes up whenever that changes, so that a server never serves
/// the segments an older WatchClub left in the cache folder
pub(super) const FORMAT_VERSION: u32 = 5;

/// The margin that keeps a Keyframe on the right side of a cut, in seconds: less than a frame
const CUT_MARGIN: f64 = 0.001;

/// How far every segment's times sit from the video's own, in seconds. A video's first frames are
/// decoded before they're shown, so the first segment's times would otherwise be negative, which
/// players read as a huge number. The same offset on every run keeps the segments of any two runs
/// on one timeline
const STREAM_TIME_OFFSET: f64 = 10.0;

/// How long an audio run reads before its own start, in seconds: longer than a frame of any
/// source codec, so that its decoder holds samples from before the grid point it cuts at
const AUDIO_LOOK_BEHIND: f64 = 0.5;

/// The options of the fMP4 segments: fragments that hold the file's own times, with headers that
/// every run writes the same way, so that players join the segments of any two runs.
///
/// `flush_packets` writes a segment to disk before ffmpeg names it on its output. Without it,
/// ffmpeg names a finished segment while its bytes are still in the muxer's buffer, and only
/// writes them when it opens the next one: the server would move and serve a segment that holds
/// nothing yet, and the run it stops on its last segment would never write that one at all.
const MP4_OPTIONS: &str = "movflags=+frag_custom+delay_moov+default_base_moof+empty_moov+frag_discont\
    :use_editlist=0:movie_timescale=1000:avoid_negative_ts=disabled:flush_packets=1";

/// What one ffmpeg run makes: a stretch of one stream of a Media File.
pub(super) struct RunPlan {
    /// The Media File it reads, which its trace names
    pub(super) media_file_id: MediaFileId,
    /// The file on disk: the video, or the Subtitle File a Text Track is in
    pub(super) file: PathBuf,
    /// The track's place among the file's streams
    pub(super) stream_index: i32,
    pub(super) output: RunOutput,
    /// What the segments it makes are, which the stream says
    pub(super) format: SegmentFormat,
    pub(super) segments: Segments,
    /// The segment a player asked for, which the run makes first and keeps
    pub(super) segment: usize,
    /// Where it writes, which the server deletes once it ends
    pub(super) runs_folder: PathBuf,
    /// Where its finished segments go, which every viewer reads
    pub(super) stream_folder: PathBuf,
    /// Stops the run when the server stops
    pub(super) shutdown: CancellationToken,
}

/// What a run makes of the track it reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum RunOutput {
    /// The video as the file holds it
    CopiedVideo {
        /// Its codec, such as `hevc`, which says the fMP4 tag Apple devices need
        codec: String,
    },
    /// The video re-encoded in H.264
    EncodedVideo(EncodedVideo),
    /// One Audio Track, in stereo AAC
    Audio,
    /// One Text Track, in WebVTT
    Subtitles,
}

impl RunOutput {
    /// Returns what the stream it makes holds, which its traces and metrics name.
    pub(super) const fn kind(&self) -> StreamKind {
        match self {
            Self::CopiedVideo { .. } => StreamKind::Original,
            Self::EncodedVideo(_) => StreamKind::Encoded,
            Self::Audio => StreamKind::Audio,
            Self::Subtitles => StreamKind::Subtitles,
        }
    }
}

/// Why a run stopped, which its trace names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StoppedBy {
    /// ffmpeg ended, having read the file to its end or failed
    Ffmpeg,
    /// It made no segment for 20 seconds, so the server killed it
    Silence,
    /// It made the segments it planned
    Plan,
}

impl StoppedBy {
    const fn name(self) -> &'static str {
        match self {
            Self::Ffmpeg => "ffmpeg",
            Self::Silence => "silence",
            Self::Plan => "plan",
        }
    }
}

/// An ffmpeg run in progress, which requests for the segments it makes wait on.
#[derive(Debug)]
pub(super) struct Run {
    /// The first segment it keeps: the one that was asked for
    kept_from: usize,
    last_segment: usize,
    progress: watch::Sender<RunProgress>,
}

/// How far a run got: what it has made, and whether it ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct RunProgress {
    /// The last segment it moved into the stream's folder
    made: Option<usize>,
    has_ended: bool,
}

/// What a request waiting for a segment got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wait {
    /// The run made the segment
    Made,
    /// The run ended without making it, so another run has to
    RunEnded,
    /// The run is still going after the wait: the player gives up before the server does
    TimedOut,
}

impl Run {
    /// Starts a run that makes the planned segments, and returns it while it goes.
    pub(super) fn start(plan: RunPlan) -> Arc<Self> {
        let (progress, _) = watch::channel(RunProgress::default());
        let run = Arc::new(Self {
            kept_from: plan.segment,
            last_segment: plan.last_segment(),
            progress: progress.clone(),
        });

        let kind = plan.output.kind();
        let span = tracing::info_span!(
            "playback.run",
            media_file.id = %plan.media_file_id,
            playback.stream.kind = kind.name(),
            playback.run.first_segment = plan.first_segment(),
            playback.run.last_segment = plan.last_segment(),
            playback.run.segments_made = tracing::field::Empty,
            playback.run.stopped_by = tracing::field::Empty,
        );
        tokio::spawn(
            async move {
                observability::run_started(kind);
                let shutdown = plan.shutdown.clone();
                // Dropping the run kills its ffmpeg, which `kill_on_drop` takes care of
                let result = tokio::select! {
                    () = shutdown.cancelled() => Ok(()),
                    result = make_segments(&plan, &progress) => result,
                };
                observability::run_ended(kind);
                if let Err(error) = result {
                    tracing::event!(
                        name: "playback.run.failed",
                        Level::ERROR,
                        playback.stream.kind = kind.name(),
                        exception.message = %format_args!("{error:#}"),
                        "an ffmpeg run failed, so a player waits for its segments",
                    );
                }
                progress.send_modify(|progress| progress.has_ended = true);
            }
            .instrument(span),
        );
        run
    }

    /// Returns whether the run plans to make this segment, so that a request for it waits rather
    /// than starting another run.
    pub(super) fn makes(&self, segment: usize) -> bool {
        self.is_going() && (self.kept_from..=self.last_segment).contains(&segment)
    }

    /// Returns whether the run is still making segments.
    pub(super) fn is_going(&self) -> bool {
        !self.progress.borrow().has_ended
    }

    /// Writes the header that a stream's segments need, with a run that reads one frame of the
    /// file. Every run writes the same header, so a player that seeks before anything is made
    /// doesn't wait for 2 minutes of segments.
    pub(super) async fn make_header(plan: RunPlan) -> anyhow::Result<()> {
        let folder = plan.runs_folder.join(run_folder_name());
        tokio::fs::create_dir_all(&folder)
            .await
            .with_context(|| format!("failed to make the run's folder {}", folder.display()))?;

        let result = write_header(&plan, &folder).await;
        let _ = tokio::fs::remove_dir_all(&folder).await;
        result
    }

    /// Waits until the run makes the segment, ends without it, or takes longer than players do.
    pub(super) async fn wait_for(&self, segment: usize, timeout: Duration) -> Wait {
        let mut progress = self.progress.subscribe();
        let made_or_ended = progress.wait_for(|progress| {
            progress.made.is_some_and(|made| made >= segment) || progress.has_ended
        });

        match time::timeout(timeout, made_or_ended).await {
            // The run holds the sender while a request waits on it, so the channel can't close
            Ok(Err(_)) => Wait::RunEnded,
            Ok(Ok(progress)) if progress.has_ended => Wait::RunEnded,
            Ok(Ok(_)) => Wait::Made,
            Err(_) => Wait::TimedOut,
        }
    }
}

/// Runs ffmpeg on one frame of the file, and moves the header it writes into the stream's folder.
async fn write_header(plan: &RunPlan, folder: &Path) -> anyhow::Result<()> {
    // One frame is enough for the header, which says what the stream holds, not what's in it
    let frames = match plan.output {
        RunOutput::CopiedVideo { .. } | RunOutput::EncodedVideo(_) => arguments(["-frames:v", "1"]),
        RunOutput::Audio => arguments(["-frames:a", "1"]),
        // A WebVTT segment stands on its own, so no path of a subtitle stream names a header
        RunOutput::Subtitles => anyhow::bail!("a subtitle stream has no header"),
    };
    let header_arguments = [
        input_arguments(plan),
        frames,
        output_arguments(plan),
        segment_arguments(plan, folder),
    ]
    .concat();

    let ffmpeg = Command::new("ffmpeg")
        .args(&header_arguments)
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .context("failed to start ffmpeg")?;
    if !ffmpeg.status.success() {
        let errors = String::from_utf8_lossy(&ffmpeg.stderr);
        anyhow::bail!("ffmpeg wrote no header: {}", errors.trim());
    }

    tokio::fs::create_dir_all(&plan.stream_folder)
        .await
        .context("failed to make the stream's folder")?;
    move_file(
        &stream_path::header_path(folder),
        &stream_path::header_path(&plan.stream_folder),
    )
    .await
}

impl RunPlan {
    /// Returns the segment the run starts reading at: the one before the segment asked for, which
    /// it throws away, so that the decoder and the audio encoder get what came before. A subtitle
    /// run starts at its own segment, as text keeps no state from one to the next.
    const fn first_segment(&self) -> usize {
        match self.output {
            RunOutput::CopiedVideo { .. } | RunOutput::EncodedVideo(_) | RunOutput::Audio => {
                self.segment.saturating_sub(1)
            }
            RunOutput::Subtitles => self.segment,
        }
    }

    /// Returns the last segment it plans to make: about 2 minutes of video later, or the segment
    /// itself for subtitles, which a run makes one of.
    fn last_segment(&self) -> usize {
        match self.output {
            RunOutput::CopiedVideo { .. } | RunOutput::EncodedVideo(_) | RunOutput::Audio => {
                self.segments.last_in_run(self.segment)
            }
            RunOutput::Subtitles => self.segment,
        }
    }

    /// Returns when the run's output starts, in seconds from the file's first frame: the start of
    /// its first segment. An audio run starts on the AAC frame grid instead, which every run of
    /// the Audio Track shares.
    fn start_time(&self) -> f64 {
        match self.output {
            RunOutput::Audio => self.audio_start().seconds(),
            RunOutput::CopiedVideo { .. } | RunOutput::EncodedVideo(_) | RunOutput::Subtitles => {
                self.segment_start()
            }
        }
    }

    /// Returns where an audio run starts its audio: the first grid point at or after its first
    /// segment.
    fn audio_start(&self) -> audio::FrameGridPoint {
        audio::FrameGridPoint::at_or_after(self.segment_start())
    }

    /// Returns when the run's first segment starts, in seconds from the file's first frame: a
    /// Keyframe for a video or audio run, and the start of its 2 minutes of text for a subtitle
    /// one.
    fn segment_start(&self) -> f64 {
        self.segments
            .start(self.first_segment())
            .unwrap_or_default()
    }

    /// Returns where ffmpeg seeks in the file before reading, or None when it reads the file from
    /// its start.
    ///
    /// An audio run seeks a little earlier than it starts, so that its decoder holds audio from
    /// before the grid point its trim cuts at. Seeking to the file's own start would instead drop
    /// the audio frame that straddles it, which puts the run's AAC frames off the grid.
    fn seek_time(&self) -> Option<f64> {
        match self.output {
            RunOutput::Audio => {
                let seek = self.start_time() - AUDIO_LOOK_BEHIND;
                (seek > 0.0).then_some(seek)
            }
            RunOutput::CopiedVideo { .. } | RunOutput::EncodedVideo(_) | RunOutput::Subtitles => {
                Some(self.start_time())
            }
        }
    }

    /// Returns where ffmpeg cuts the segments, in seconds from the run's start: it counts its
    /// times from the first frame it reads.
    fn cut_times(&self) -> Vec<f64> {
        let start = self.start_time();
        (self.first_segment() + 1..self.segments.count())
            .filter_map(|number| self.segments.start(number))
            .map(|cut| cut - start)
            .collect()
    }
}

/// Runs ffmpeg and moves every segment it finishes into the stream's folder, until it has made the
/// segments it planned, stops making any, or ends.
async fn make_segments(
    plan: &RunPlan,
    progress: &watch::Sender<RunProgress>,
) -> anyhow::Result<()> {
    let folder = plan.runs_folder.join(run_folder_name());
    tokio::fs::create_dir_all(&folder)
        .await
        .with_context(|| format!("failed to make the run's folder {}", folder.display()))?;

    let result = match plan.output {
        RunOutput::CopiedVideo { .. } | RunOutput::EncodedVideo(_) | RunOutput::Audio => {
            read_segments(plan, &folder, progress).await
        }
        RunOutput::Subtitles => subtitles::make_segment(plan, &folder, progress).await,
    };

    // Whatever happened, what ffmpeg wrote is either in the stream's folder or of no use
    let _ = tokio::fs::remove_dir_all(&folder).await;
    result
}

/// Records what the run did in its trace, which every kind of run reports the same way.
fn report(segments_made: usize, stopped_by: StoppedBy) {
    let span = tracing::Span::current();
    span.record("playback.run.segments_made", segments_made);
    span.record("playback.run.stopped_by", stopped_by.name());
}

/// Starts ffmpeg, then moves in each segment as it names it on its output.
async fn read_segments(
    plan: &RunPlan,
    folder: &Path,
    progress: &watch::Sender<RunProgress>,
) -> anyhow::Result<()> {
    let run_arguments = ffmpeg_arguments(plan, folder);
    let mut ffmpeg = Command::new("ffmpeg")
        .args(&run_arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .context("failed to start ffmpeg")?;

    let finished = ffmpeg.stdout.take().expect("ffmpeg's output is a pipe");
    let errors = ffmpeg.stderr.take().expect("ffmpeg's errors are a pipe");
    let errors = tokio::spawn(last_error_lines(errors));

    let mut finished = BufReader::new(finished).lines();
    let mut made = 0_usize;
    let stopped_by = loop {
        let line = match time::timeout(SILENCE_TIMEOUT, finished.next_line()).await {
            Ok(Ok(Some(line))) => line,
            Ok(Ok(None)) => break StoppedBy::Ffmpeg,
            Ok(Err(error)) => return Err(error).context("failed to read what ffmpeg finished"),
            Err(_) => break StoppedBy::Silence,
        };

        let Some(number) = stream_path::segment_number(&line) else {
            continue;
        };
        // Temporary debugging: what ffmpeg left in its folder when it named the segment
        let named_bytes =
            tokio::fs::metadata(stream_path::segment_path(plan.format, folder, number))
                .await
                .map_or(-1, |file| i64::try_from(file.len()).unwrap_or(-2));
        tracing::event!(
            name: "playback.run.named",
            Level::INFO,
            playback.segment.number = number,
            playback.run.folder = folder.display().to_string(),
            playback.segment.bytes = named_bytes,
            "ffmpeg named a segment",
        );
        if number >= plan.segment {
            move_in(plan, folder, number).await?;
            made += 1;
            progress.send_modify(|progress| progress.made = Some(number));
        }
        if number >= plan.last_segment() {
            break StoppedBy::Plan;
        }
    };

    let failure = stop(&mut ffmpeg, stopped_by).await;
    report(made, stopped_by);

    if stopped_by == StoppedBy::Silence {
        tracing::event!(
            name: "playback.run.stalled",
            Level::WARN,
            playback.stream.kind = plan.output.kind().name(),
            "an ffmpeg run made no segment for 20 seconds, so the server stopped it",
        );
    }
    if let Some(status) = failure {
        let errors = errors.await.unwrap_or_default();
        anyhow::bail!("ffmpeg {status}: {errors}");
    }
    Ok(())
}

/// Stops ffmpeg, and returns how it failed, or None when it did what it was asked for. A run the
/// server kills, once it has its segments or because it made none, isn't a failure: the request
/// starts another run, and a stall is only worth a warning.
async fn stop(ffmpeg: &mut Child, stopped_by: StoppedBy) -> Option<String> {
    if stopped_by == StoppedBy::Ffmpeg {
        let status = ffmpeg.wait().await.ok()?;
        return (!status.success()).then(|| format!("exited with {status}"));
    }

    let _ = ffmpeg.kill().await;
    None
}

/// Moves a finished segment into the stream's folder, with the header its segments need, so that
/// every viewer of the Media File reads them.
async fn move_in(plan: &RunPlan, folder: &Path, number: usize) -> anyhow::Result<()> {
    tokio::fs::create_dir_all(&plan.stream_folder)
        .await
        .with_context(|| {
            format!(
                "failed to make the stream's folder {}",
                plan.stream_folder.display(),
            )
        })?;

    // The header comes with the run's first segment, and every run writes the same one
    let header = stream_path::header_path(&plan.stream_folder);
    if plan.format.has_header() && !tokio::fs::try_exists(&header).await.unwrap_or(false) {
        let _ = move_file(&stream_path::header_path(folder), &header).await;
    }

    move_file(
        &stream_path::segment_path(plan.format, folder, number),
        &stream_path::segment_path(plan.format, &plan.stream_folder, number),
    )
    .await
    .with_context(|| format!("failed to keep the segment {number}"))
}

/// Moves a file the run wrote where viewers read it, once the disk holds all of it.
async fn move_file(from: &Path, to: &Path) -> anyhow::Result<()> {
    let file = tokio::fs::File::open(from)
        .await
        .with_context(|| format!("failed to open {}", from.display()))?;
    file.sync_all()
        .await
        .with_context(|| format!("failed to write {} to disk", from.display()))?;
    // Temporary debugging: how much of the file the disk holds when the server moves it
    let moved_bytes = file
        .metadata()
        .await
        .map_or(-1, |file| i64::try_from(file.len()).unwrap_or(-2));
    drop(file);

    tokio::fs::rename(from, to)
        .await
        .with_context(|| format!("failed to move {} to {}", from.display(), to.display()))?;

    let kept_bytes = tokio::fs::metadata(to)
        .await
        .map_or(-1, |file| i64::try_from(file.len()).unwrap_or(-2));
    tracing::event!(
        name: "playback.run.moved",
        Level::INFO,
        playback.file.from = from.display().to_string(),
        playback.file.to = to.display().to_string(),
        playback.file.moved_bytes = moved_bytes,
        playback.file.kept_bytes = kept_bytes,
        "the server moved a file into the stream's folder",
    );
    Ok(())
}

/// Returns the name of a folder no other run writes in, which this server deletes when it starts.
fn run_folder_name() -> String {
    static RUNS: AtomicU64 = AtomicU64::new(0);
    RUNS.fetch_add(1, Ordering::Relaxed).to_string()
}

/// Returns the last lines ffmpeg wrote about an error.
async fn last_error_lines(errors: tokio::process::ChildStderr) -> String {
    let mut lines = BufReader::new(errors).lines();
    let mut last: VecDeque<String> = VecDeque::with_capacity(ERROR_LINES + 1);
    while let Ok(Some(line)) = lines.next_line().await {
        last.push_back(line);
        if last.len() > ERROR_LINES {
            last.pop_front();
        }
    }
    Vec::from(last).join("; ")
}

/// Returns ffmpeg's arguments: it reads the file from the run's first segment, cuts the stream on
/// the Keyframes the playlists list, and names each segment it finishes on its output.
///
/// They carry the paths as the filesystem holds them, so that a name no text can hold still opens.
fn ffmpeg_arguments(plan: &RunPlan, folder: &Path) -> Vec<OsString> {
    [
        input_arguments(plan),
        output_arguments(plan),
        segment_arguments(plan, folder),
    ]
    .concat()
}

/// Returns the arguments that read the track from the run's first segment on.
fn input_arguments(plan: &RunPlan) -> Vec<OsString> {
    let mut input = arguments(["-nostdin", "-hide_banner", "-loglevel", "error", "-y"]);

    // Times counted from the file's first frame, as the Keyframes are: a file that starts at 1000
    // seconds, such as one cut out of a recording, would otherwise be cut elsewhere than its
    // playlists say. Keeping them makes the segments of every run one timeline
    input.extend(arguments(["-copyts", "-start_at_zero"]));
    if let Some(seek) = plan.seek_time() {
        input.push("-ss".into());
        input.push(seconds(seek).into());
    }

    input.push("-i".into());
    input.push(plan.file.clone().into_os_string());
    input.push("-map".into());
    input.push(format!("0:{}", plan.stream_index).into());
    input
}

/// Returns ffmpeg's arguments as it takes them: flags, each followed by the values it's written
/// with.
fn arguments<const COUNT: usize>(flags_and_values: [&str; COUNT]) -> Vec<OsString> {
    flags_and_values.map(OsString::from).into()
}

/// Returns the arguments that cut the stream into fMP4 segments where the playlists say, and name
/// each one on ffmpeg's output as it finishes it.
fn segment_arguments(plan: &RunPlan, folder: &Path) -> Vec<OsString> {
    let cuts: Vec<String> = plan.cut_times().iter().map(|cut| seconds(*cut)).collect();
    let mut segments = arguments([
        "-avoid_negative_ts",
        "disabled",
        "-muxpreload",
        "0",
        "-muxdelay",
        "0",
        "-f",
        "segment",
        "-segment_format",
        "mp4",
        "-segment_format_options",
        MP4_OPTIONS,
        "-individual_header_trailer",
        "0",
        "-segment_list",
        "pipe:1",
        "-segment_list_type",
        "flat",
        // Names each segment as it finishes it, rather than at the end. The pipe also stops a
        // run that outlives the server, which closes it
        "-segment_list_flags",
        "+live",
        "-segment_time_delta",
    ]);

    segments.push(seconds(CUT_MARGIN).into());
    // Added to the segments' times, not to the cuts, which stay where the playlists say
    segments.push("-initial_offset".into());
    segments.push(seconds(STREAM_TIME_OFFSET).into());
    segments.push("-segment_times".into());
    segments.push(cuts.join(",").into());
    segments.push("-segment_start_number".into());
    segments.push(plan.first_segment().to_string().into());
    segments.push("-segment_header_filename".into());
    segments.push(stream_path::header_path(folder).into_os_string());
    segments.push(stream_path::segment_pattern(folder).into_os_string());
    segments
}

/// Returns what ffmpeg makes of the track: the video copied or re-encoded, or the audio in stereo
/// AAC.
fn output_arguments(plan: &RunPlan) -> Vec<OsString> {
    match &plan.output {
        RunOutput::CopiedVideo { codec } => {
            let mut copied = arguments(["-c:v", "copy"]);
            // Apple devices only play HEVC in fMP4 under this tag
            if codec == "hevc" {
                copied.extend(arguments(["-tag:v", "hvc1"]));
            }
            // Drops the frames shown before the run's first segment, which a file indexes after
            // its Keyframe: without them, ffmpeg counts its cuts from the right frame
            copied.push("-bsf:v".into());
            copied.push(
                format!(
                    "noise=drop='lt(pts*tb\\,{})'",
                    seconds(plan.start_time() - CUT_MARGIN),
                )
                .into(),
            );
            copied
        }
        RunOutput::EncodedVideo(EncodedVideo {
            width,
            height,
            bit_rates,
            level,
        }) => {
            // Every segment starts on a keyframe, at the times the playlists list
            let keyframes = (plan.first_segment()..=plan.last_segment() + 1)
                .filter_map(|number| plan.segments.start(number))
                .map(seconds)
                .collect::<Vec<_>>()
                .join(",");

            let mut encoded = arguments(["-vf"]);
            encoded.push(format!("scale={width}:{height},format=yuv420p,setsar=1").into());
            encoded.extend(arguments([
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-profile:v",
                "high",
                "-level:v",
            ]));
            encoded.push(level.to_string().into());
            // The rates the master playlist states: the bit rate it targets over the file, and
            // the cap a segment can reach, with two seconds of it as the buffer x264 smooths over
            encoded.push("-b:v".into());
            encoded.push(bit_rates.average.to_string().into());
            encoded.push("-maxrate".into());
            encoded.push(bit_rates.peak.to_string().into());
            encoded.push("-bufsize".into());
            encoded.push((bit_rates.average * 2).to_string().into());
            encoded.push("-force_key_frames".into());
            encoded.push(keyframes.into());
            encoded
        }
        RunOutput::Audio => {
            // Resampled, cut at the grid point the run starts on, then started exactly there, so
            // that the AAC encoder frames it from that point as every other run of the track
            // does. Starting it there also pads the silence before a file whose audio comes after
            // its video, and steadies a track whose file times its frames in milliseconds
            let start = plan.audio_start();
            let mut aac = arguments(["-af"]);
            aac.push(
                format!(
                    "aresample={rate},atrim=start={},aresample={rate}:first_pts={}",
                    seconds(start.seconds()),
                    start.samples(),
                    rate = audio::SAMPLE_RATE,
                )
                .into(),
            );

            aac.push("-ar".into());
            aac.push(audio::SAMPLE_RATE.to_string().into());
            aac.extend(arguments(["-c:a", "aac", "-ac"]));
            aac.push(audio::CHANNELS.to_string().into());
            aac.push("-b:a".into());
            aac.push(audio::BIT_RATE.to_string().into());
            aac
        }
        // Styles and positions are dropped: subtitles show as plain text
        RunOutput::Subtitles => arguments(["-c:s", "webvtt"]),
    }
}

/// Returns the time in seconds, as ffmpeg's options take it.
fn seconds(time: f64) -> String {
    format!("{time:.6}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The segments of a video of 2 minutes cut every 6 seconds.
    fn every_six_seconds() -> Segments {
        let keyframes: Vec<f64> = (0..20).map(|number| f64::from(number) * 6.0).collect();
        Segments::of_keyframes(&keyframes, Duration::from_secs(120))
    }

    /// The plan of a run that makes this segment of the audio of a video cut every 6 seconds.
    fn audio_plan(segment: usize) -> RunPlan {
        audio_plan_of(every_six_seconds(), segment)
    }

    /// The plan of a run that makes this segment of the audio of a video cut here, as a request
    /// for it builds it.
    fn audio_plan_of(segments: Segments, segment: usize) -> RunPlan {
        plan_of(segments, segment, RunOutput::Audio, SegmentFormat::Fmp4)
    }

    /// The plan of a run that copies this segment of the video of a video cut every 6 seconds.
    fn video_plan(segment: usize) -> RunPlan {
        video_plan_of(every_six_seconds(), segment)
    }

    /// The plan of a run that copies this segment of the video of a video cut here.
    fn video_plan_of(segments: Segments, segment: usize) -> RunPlan {
        let copied_video = RunOutput::CopiedVideo {
            codec: "h264".to_owned(),
        };
        plan_of(segments, segment, copied_video, SegmentFormat::Fmp4)
    }

    /// The plan of a run that makes this segment of a Text Track cut here.
    fn subtitle_plan_of(segments: Segments, segment: usize) -> RunPlan {
        plan_of(
            segments,
            segment,
            RunOutput::Subtitles,
            SegmentFormat::WebVtt,
        )
    }

    fn plan_of(
        segments: Segments,
        segment: usize,
        output: RunOutput,
        format: SegmentFormat,
    ) -> RunPlan {
        RunPlan {
            media_file_id: MediaFileId::from_bytes(*uuid::Uuid::from_u128(1).as_bytes()),
            file: PathBuf::from("/movies/film.mkv"),
            stream_index: 0,
            output,
            format,
            segment,
            segments,
            runs_folder: PathBuf::from("/cache/runs"),
            stream_folder: PathBuf::from("/cache/stream"),
            shutdown: CancellationToken::new(),
        }
    }

    #[test]
    fn keeps_every_segment_after_the_one_it_starts_on() {
        let from_start = audio_plan(0);
        assert_eq!(from_start.first_segment(), 0);
        assert_eq!(from_start.segment, 0);

        let after_a_seek = audio_plan(6);
        assert_eq!(after_a_seek.first_segment(), 5);
        assert_eq!(after_a_seek.segment, 6);
    }

    #[test]
    fn makes_the_segment_it_was_asked_for_after_a_longer_one() {
        // A video whose first Keyframes are 3 minutes apart, so its first segment is a run of its
        // own: the run of the second one still makes it
        let segments = Segments::of_keyframes(&[0.0, 180.0, 186.0], Duration::from_secs(200));

        let plan = audio_plan_of(segments, 1);

        assert!(
            plan.last_segment() >= 1,
            "{} is segment 1",
            plan.last_segment(),
        );
    }

    #[test]
    fn cuts_the_segments_the_playlist_lists() {
        let plan = video_plan(6);

        let cuts = plan.cut_times();

        // The run starts at 30 s, and cuts every 6 seconds after it
        assert_eq!(cuts.len(), 14);
        assert!((cuts[0] - 6.0).abs() < 1e-9, "{} is 6 s", cuts[0]);
    }

    #[test]
    fn starts_on_the_keyframe_of_its_first_segment() {
        let segments = Segments::of_keyframes(&[0.0, 7.3, 14.0], Duration::from_secs(20));

        let plan = video_plan_of(segments, 2);

        assert!(
            (plan.start_time() - 7.3).abs() < 1e-9,
            "{}",
            plan.start_time()
        );
        assert_eq!(plan.seek_time(), Some(plan.start_time()));
    }

    #[test]
    fn starts_an_audio_run_on_the_aac_frame_grid() {
        let segments = Segments::of_keyframes(&[0.0, 7.3, 14.0], Duration::from_secs(20));

        let plan = audio_plan_of(segments, 2);

        let start = plan.start_time();
        assert!(
            (start - audio::FrameGridPoint::at_or_after(7.3).seconds()).abs() < 1e-9,
            "{start}",
        );
        assert!(start >= 7.3, "{start} is at or after the Keyframe");
        // It reads from before its start, so that its decoder holds the audio around it
        assert_eq!(plan.seek_time(), Some(start - AUDIO_LOOK_BEHIND));
    }

    #[test]
    fn reads_the_first_audio_run_from_the_file_start() {
        let plan = audio_plan(0);

        assert_eq!(plan.start_time(), 0.0);
        // Seeking to the file's start would drop the audio frame that straddles it
        assert_eq!(plan.seek_time(), None);
    }

    #[test]
    fn makes_one_subtitle_segment_from_the_one_asked_for() {
        let video = Segments::of_keyframes(&[0.0], Duration::from_secs(300));
        let segments = Segments::of_subtitles(&video);

        let plan = subtitle_plan_of(segments, 1);

        assert_eq!(plan.first_segment(), 1, "it reads nothing earlier");
        assert_eq!(plan.last_segment(), 1);
    }
}
