//! The ffmpeg runs that make a stream's segments: each one makes about 2 minutes of one stream,
//! starting one segment before the one a player asked for, and the server moves every segment it
//! finishes into the stream's folder.
//!
//! A run starts early and throws its first segment away, so that the decoder and the audio encoder
//! get what came before: the segments it keeps then hold the same frames, at the same times, as a
//! run that started anywhere else. Their playlists make this work: every run cuts the video on the
//! same Keyframes.
//!
//! A subtitle run converts one 2-minute segment of a Text Track to WebVTT, from the video or its
//! Subtitle File. Text keeps no state from one segment to the next, so it reads nothing earlier.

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
    stream_path::{self, StreamId},
};
use crate::domain::library::media_files::MediaFileId;

/// How long a run can make nothing before the server kills it: less than the 30 seconds players
/// hold ahead, so that a stuck run costs one short wait
const SILENCE_TIMEOUT: Duration = Duration::from_secs(20);

/// The lines of ffmpeg's errors a failed run logs
const ERROR_LINES: usize = 10;

/// How the segments are made, which goes up whenever that changes, so that a server never serves
/// the segments an older WatchClub left in the cache folder
pub(super) const FORMAT_VERSION: u32 = 2;

/// The margin that keeps a Keyframe on the right side of a cut, in seconds: less than a frame
const CUT_MARGIN: f64 = 0.001;

/// How many units of its 90 kHz clock a second holds, which a WebVTT segment's timestamp map
/// counts the video's times in
const TIMESTAMP_CLOCK_RATE: f64 = 90_000.0;

/// The name a run's ffmpeg writes a subtitle segment under, before the server adds its timestamp
/// map and moves it into the stream's folder
const CONVERTED_SUBTITLES: &str = "converted.vtt";

/// The encoding a Text Track is read in when its text isn't UTF-8, which ffmpeg refuses: what the
/// French SRTs of OpenSubtitles and Bazarr are usually written in
const FALLBACK_CHARSET: &str = "windows-1252";

/// How far every segment's times sit from the video's own, in seconds. A video's first frames are
/// decoded before they're shown, so the first segment's times would otherwise be negative, which
/// players read as a huge number. The same offset on every run keeps the segments of any two runs
/// on one timeline
const STREAM_TIME_OFFSET: f64 = 10.0;

/// The options of the fMP4 segments: fragments that hold the file's own times, with headers that
/// every run writes the same way, so that players join the segments of any two runs.
const MP4_OPTIONS: &str = "movflags=+frag_custom+delay_moov+default_base_moof+empty_moov+frag_discont\
    :use_editlist=0:movie_timescale=1000:avoid_negative_ts=disabled";

/// What one ffmpeg run makes: a stretch of one stream of a Media File.
pub(super) struct RunPlan {
    /// The Media File it reads, which its trace names
    pub(super) media_file_id: MediaFileId,
    /// The stream it makes segments of, which names them in the cache folder
    pub(super) stream: StreamId,
    /// The file on disk: the video, or the Subtitle File a Text Track is in
    pub(super) file: PathBuf,
    /// The track's place among the file's streams
    pub(super) stream_index: i32,
    pub(super) output: RunOutput,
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
        RunOutput::Audio => arguments(["-frames:a", "1"]),
        RunOutput::CopiedVideo { .. } | RunOutput::EncodedVideo(_) => arguments(["-frames:v", "1"]),
        // A WebVTT segment stands on its own, so a subtitle stream has no header to write
        RunOutput::Subtitles => anyhow::bail!("subtitles have no header"),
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
            RunOutput::Subtitles => self.segment,
            _ => self.segment.saturating_sub(1),
        }
    }

    /// Returns the last segment it plans to make: about 2 minutes of video later, or its one
    /// segment for subtitles.
    fn last_segment(&self) -> usize {
        match self.output {
            RunOutput::Subtitles => self.segment,
            _ => self.segments.last_in_run(self.segment),
        }
    }

    /// Returns when the run starts reading the file, in seconds from its first frame: the start of
    /// its first segment, which is a Keyframe.
    fn start_time(&self) -> f64 {
        self.segments
            .start(self.first_segment())
            .unwrap_or_default()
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
        RunOutput::Subtitles => make_subtitle_segment(plan, &folder, progress).await,
        _ => read_segments(plan, &folder, progress).await,
    };

    // Whatever happened, what ffmpeg wrote is either in the stream's folder or of no use
    let _ = tokio::fs::remove_dir_all(&folder).await;
    result
}

/// Converts the run's 2 minutes of a Text Track to WebVTT, adds the timestamp map Apple requires,
/// and moves the segment into the stream's folder. A stretch without cues gives a segment holding
/// none.
async fn make_subtitle_segment(
    plan: &RunPlan,
    folder: &Path,
    progress: &watch::Sender<RunProgress>,
) -> anyhow::Result<()> {
    let converted = folder.join(CONVERTED_SUBTITLES);
    convert_subtitles(plan, &converted).await?;

    let cues = tokio::fs::read_to_string(&converted)
        .await
        .context("failed to read the subtitles ffmpeg converted")?;
    let segment = stream_path::segment_path(plan.stream, folder, plan.segment);
    tokio::fs::write(&segment, webvtt_segment(&cues))
        .await
        .context("failed to write a subtitle segment")?;

    tokio::fs::create_dir_all(&plan.stream_folder)
        .await
        .context("failed to make the stream's folder")?;
    move_file(
        &segment,
        &stream_path::segment_path(plan.stream, &plan.stream_folder, plan.segment),
    )
    .await?;

    progress.send_modify(|progress| progress.made = Some(plan.segment));
    let span = tracing::Span::current();
    span.record("playback.run.segments_made", 1);
    span.record("playback.run.stopped_by", StoppedBy::Plan.name());
    Ok(())
}

/// Converts the run's stretch of the Text Track to WebVTT, reading its text as Windows-1252 when
/// it isn't valid UTF-8, which ffmpeg refuses to convert.
///
/// A run that fails both ways reports its first error, which says what went wrong: the second only
/// says the text isn't Windows-1252 either.
async fn convert_subtitles(plan: &RunPlan, output: &Path) -> anyhow::Result<()> {
    let Err(error) = convert_subtitles_read_as(plan, output, None).await else {
        return Ok(());
    };

    convert_subtitles_read_as(plan, output, Some(FALLBACK_CHARSET))
        .await
        .map_err(|_| error)
}

/// Runs ffmpeg over the segment's stretch of the Text Track, reading its text in this encoding, or
/// in UTF-8 when it's given none.
async fn convert_subtitles_read_as(
    plan: &RunPlan,
    output: &Path,
    charset: Option<&str>,
) -> anyhow::Result<()> {
    let ffmpeg = Command::new("ffmpeg")
        .args(subtitle_arguments(plan, output, charset))
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .context("failed to start ffmpeg")?;

    if !ffmpeg.status.success() {
        let errors = String::from_utf8_lossy(&ffmpeg.stderr);
        anyhow::bail!("ffmpeg converted no subtitles: {}", errors.trim());
    }
    Ok(())
}

/// Returns the WebVTT segment a player reads: the cues ffmpeg converted, under the header and the
/// timestamp map that ties their times to the video's, which Apple requires.
///
/// The cues keep the file's own times, which the video's segments sit `STREAM_TIME_OFFSET` ahead
/// of, so the map holds that offset. ffmpeg writes its own `WEBVTT` line first, which this one
/// replaces.
fn webvtt_segment(converted: &str) -> String {
    let cues = converted
        .trim_start_matches('\u{feff}')
        .split_once('\n')
        .map_or("", |(_webvtt_line, cues)| cues.trim_start());

    format!(
        "WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:{:.0},LOCAL:00:00:00.000\n\n{cues}",
        STREAM_TIME_OFFSET * TIMESTAMP_CLOCK_RATE,
    )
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
    let span = tracing::Span::current();
    span.record("playback.run.segments_made", made);
    span.record("playback.run.stopped_by", stopped_by.name());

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
    if !tokio::fs::try_exists(&header).await.unwrap_or(false) {
        let _ = move_file(&stream_path::header_path(folder), &header).await;
    }

    let segment = stream_path::segment_path(plan.stream, &plan.stream_folder, number);
    move_file(
        &stream_path::segment_path(plan.stream, folder, number),
        &segment,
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
    drop(file);

    tokio::fs::rename(from, to)
        .await
        .with_context(|| format!("failed to move {} to {}", from.display(), to.display()))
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

/// Returns ffmpeg's arguments for a subtitle run: it reads the segment's 2 minutes of the Text
/// Track, from the video or its Subtitle File, and writes them as WebVTT.
///
/// `-to` stops it at the segment's end, counted in the file's own times, which `-copyts` keeps: an
/// output `-t` counts from zero, so it would leave every segment after the first without cues.
fn subtitle_arguments(plan: &RunPlan, output: &Path, charset: Option<&str>) -> Vec<OsString> {
    // The encoding of the text goes with the input it's read from
    let mut subtitles = match charset {
        Some(charset) => arguments(["-sub_charenc", charset]),
        None => Vec::new(),
    };
    subtitles.extend(input_arguments(plan));

    subtitles.push("-to".into());
    subtitles.push(seconds(plan.segments.end(plan.segment)).into());
    subtitles.extend(output_arguments(plan));
    subtitles.extend(arguments(["-f", "webvtt"]));
    subtitles.push(output.to_path_buf().into_os_string());
    subtitles
}

/// Returns the arguments that read the track from the run's first segment on.
fn input_arguments(plan: &RunPlan) -> Vec<OsString> {
    let mut input = arguments(["-nostdin", "-hide_banner", "-loglevel", "error", "-y"]);

    // Times counted from the file's first frame, as the Keyframes are: a file that starts at 1000
    // seconds, such as one cut out of a recording, would otherwise be cut elsewhere than its
    // playlists say. Keeping them makes the segments of every run one timeline
    input.extend(arguments(["-copyts", "-start_at_zero", "-ss"]));
    input.push(seconds(plan.start_time()).into());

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
            bit_rate,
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
            encoded.push("-b:v".into());
            encoded.push(bit_rate.to_string().into());
            encoded.push("-maxrate".into());
            encoded.push((bit_rate * 6 / 5).to_string().into());
            encoded.push("-bufsize".into());
            encoded.push((bit_rate * 2).to_string().into());
            encoded.push("-force_key_frames".into());
            encoded.push(keyframes.into());
            encoded
        }
        // The audio of a run starts on the frame of the file that holds its first segment's start,
        // so two runs can differ by one frame of the file's audio, which players stitch over
        RunOutput::Audio => {
            let mut aac = arguments(["-ar"]);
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

    /// The plan of a run that makes this segment of a video cut every 6 seconds.
    fn plan(segment: usize, output: RunOutput) -> RunPlan {
        let keyframes: Vec<f64> = (0..20).map(|number| f64::from(number) * 6.0).collect();
        let segments = Segments::of_keyframes(&keyframes, Duration::from_secs(120));
        plan_of(segments, segment, output)
    }

    /// The plan of a run that makes this segment of a video cut here, as a request for it builds
    /// it.
    fn plan_of(segments: Segments, segment: usize, output: RunOutput) -> RunPlan {
        RunPlan {
            media_file_id: MediaFileId::from_bytes(*uuid::Uuid::from_u128(1).as_bytes()),
            stream: StreamId::Audio {
                track: stream_path::TrackId::new(uuid::Uuid::from_u128(2)),
            },
            file: PathBuf::from("/movies/film.mkv"),
            stream_index: 0,
            output,
            segment,
            segments,
            runs_folder: PathBuf::from("/cache/runs"),
            stream_folder: PathBuf::from("/cache/stream"),
            shutdown: CancellationToken::new(),
        }
    }

    #[test]
    fn keeps_every_segment_after_the_one_it_starts_on() {
        let from_start = plan(0, RunOutput::Audio);
        assert_eq!(from_start.first_segment(), 0);
        assert_eq!(from_start.segment, 0);

        let after_a_seek = plan(6, RunOutput::Audio);
        assert_eq!(after_a_seek.first_segment(), 5);
        assert_eq!(after_a_seek.segment, 6);
    }

    #[test]
    fn makes_the_segment_it_was_asked_for_after_a_longer_one() {
        // A video whose first Keyframes are 3 minutes apart, so its first segment is a run of its
        // own: the run of the second one still makes it
        let segments = Segments::of_keyframes(&[0.0, 180.0, 186.0], Duration::from_secs(200));

        let plan = plan_of(segments, 1, RunOutput::Audio);

        assert!(
            plan.last_segment() >= 1,
            "{} is segment 1",
            plan.last_segment(),
        );
    }

    #[test]
    fn cuts_the_segments_the_playlist_lists() {
        let plan = plan(6, RunOutput::Audio);

        let cuts = plan.cut_times();

        // The run starts at 30 s, and cuts every 6 seconds after it
        assert_eq!(cuts.len(), 14);
        assert!((cuts[0] - 6.0).abs() < 1e-9, "{} is 6 s", cuts[0]);
    }

    #[test]
    fn starts_on_the_keyframe_of_its_first_segment() {
        let segments = Segments::of_keyframes(&[0.0, 7.3, 14.0], Duration::from_secs(20));

        let plan = plan_of(segments, 2, RunOutput::Audio);

        assert!(
            (plan.start_time() - 7.3).abs() < 1e-9,
            "{}",
            plan.start_time()
        );
    }

    #[test]
    fn makes_one_subtitle_segment_from_the_one_asked_for() {
        let segments = Segments::of_subtitles(&[0.0], Duration::from_secs(300));

        let plan = plan_of(segments, 1, RunOutput::Subtitles);

        assert_eq!(plan.first_segment(), 1, "it reads nothing earlier");
        assert_eq!(plan.last_segment(), 1);
    }

    /// The arguments of the run's ffmpeg, as text, which the tests read flag by flag.
    fn written(arguments: &[OsString]) -> Vec<String> {
        arguments
            .iter()
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect()
    }

    /// Returns the value written after the flag, such as `240.000000` for `-to`.
    fn value_of(arguments: &[String], flag: &str) -> Option<String> {
        let written = arguments.iter().position(|argument| argument == flag)?;
        arguments.get(written + 1).cloned()
    }

    #[test]
    fn reads_only_the_segments_own_stretch_of_the_text_track() {
        let segments = Segments::of_subtitles(&[0.0], Duration::from_secs(300));
        let plan = plan_of(segments, 1, RunOutput::Subtitles);

        let arguments = written(&subtitle_arguments(
            &plan,
            Path::new("/cache/cues.vtt"),
            None,
        ));

        // The second of three 2-minute segments, read between its own start and end
        assert_eq!(value_of(&arguments, "-ss").as_deref(), Some("120.000000"));
        assert_eq!(value_of(&arguments, "-to").as_deref(), Some("240.000000"));
        assert!(!arguments.contains(&"-t".to_owned()), "{arguments:?}");
    }

    #[test]
    fn reads_a_text_track_in_the_encoding_it_is_given() {
        let segments = Segments::of_subtitles(&[0.0], Duration::from_secs(300));
        let plan = plan_of(segments, 0, RunOutput::Subtitles);

        let arguments = written(&subtitle_arguments(
            &plan,
            Path::new("/cache/cues.vtt"),
            Some(FALLBACK_CHARSET),
        ));

        assert_eq!(
            value_of(&arguments, "-sub_charenc").as_deref(),
            Some(FALLBACK_CHARSET),
        );
        // ffmpeg reads the encoding of a file as it opens it
        let charset = arguments.iter().position(|a| a == "-sub_charenc").unwrap();
        let input = arguments.iter().position(|a| a == "-i").unwrap();
        assert!(charset < input, "{arguments:?}");
    }

    #[test]
    fn writes_the_cues_under_the_timestamp_map() {
        let converted = "WEBVTT\n\n00:02.250 --> 00:05.500\nThis blade has a dark past.\n";

        let segment = webvtt_segment(converted);

        assert_eq!(
            segment,
            "WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:900000,LOCAL:00:00:00.000\n\n\
             00:02.250 --> 00:05.500\nThis blade has a dark past.\n",
        );
    }

    #[test]
    fn writes_a_segment_without_cues_for_a_stretch_without_any() {
        let segment = webvtt_segment("WEBVTT\n");

        assert_eq!(
            segment,
            "WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:900000,LOCAL:00:00:00.000\n\n",
        );
    }
}
