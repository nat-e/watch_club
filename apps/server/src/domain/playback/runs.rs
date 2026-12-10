//! The ffmpeg runs that make a stream's segments: each one makes about 2 minutes of one stream,
//! starting one segment before the one a player asked for, and the server moves every segment it
//! finishes into the stream's folder.
//!
//! A run starts early and throws its first segment away, so that the decoder and the audio encoder
//! get what came before: the segments it keeps then hold the same frames, at the same times, as a
//! run that started anywhere else. Their playlists make this work: every run cuts the video on the
//! same Keyframes.

use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use anyhow::Context;
use opentelemetry::KeyValue;
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::{Child, Command},
    sync::watch,
    time,
};
use tokio_util::sync::CancellationToken;
use tracing::{Instrument, Level};

use super::{
    observability, qualities::VideoOutput, segments::Segments, stream_path::INIT_FILE_NAME,
};

/// How long a run can make nothing before the server kills it: less than the 30 seconds players
/// hold ahead, so that a stuck run costs one short wait
const SILENCE_TIMEOUT: Duration = Duration::from_secs(20);

/// The lines of ffmpeg's errors a failed run logs
const ERROR_LINES: usize = 10;

/// How the segments are made, which goes up whenever that changes, so that a server never serves
/// the segments an older WatchClub left in the cache folder
pub(super) const FORMAT_VERSION: u32 = 2;

/// The rate every Audio Track is encoded at, which keeps one AAC frame grid whatever the file holds
const AUDIO_SAMPLE_RATE: u32 = 48_000;

/// The margin that keeps a Keyframe on the right side of a cut, in seconds: less than a frame
const CUT_MARGIN: f64 = 0.001;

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
    /// The video on disk
    pub(super) file: PathBuf,
    /// The track's place among the file's streams
    pub(super) stream_index: i32,
    pub(super) output: RunOutput,
    pub(super) segments: Segments,
    /// The segment it starts at, which it throws away unless the stream starts there
    pub(super) first_segment: usize,
    /// The last segment it plans to make
    pub(super) last_segment: usize,
    /// Where it writes, which the server deletes once it ends
    pub(super) runs_folder: PathBuf,
    /// Where its finished segments go, which every viewer reads
    pub(super) stream_folder: PathBuf,
    /// What the stream makes, for traces and metrics: original, encoded or audio
    pub(super) kind: &'static str,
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
    EncodedVideo(VideoOutput),
    /// One Audio Track, in stereo AAC
    Audio,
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
            kept_from: plan.kept_segment(),
            last_segment: plan.last_segment,
            progress: progress.clone(),
        });

        let span = tracing::info_span!(
            "playback.run",
            playback.stream.kind = plan.kind,
            playback.run.first_segment = plan.first_segment,
            playback.run.last_segment = plan.last_segment,
            playback.run.segments_made = tracing::field::Empty,
            playback.run.stopped_by = tracing::field::Empty,
        );
        tokio::spawn(
            async move {
                observability::run_started(plan.kind);
                let shutdown = plan.shutdown.clone();
                // Dropping the run kills its ffmpeg, which `kill_on_drop` takes care of
                let result = tokio::select! {
                    () = shutdown.cancelled() => Ok(()),
                    result = make_segments(&plan, &progress) => result,
                };
                observability::run_ended(plan.kind);
                if let Err(error) = result {
                    tracing::event!(
                        name: "playback.run.failed",
                        Level::ERROR,
                        playback.stream.kind = plan.kind,
                        error = format!("{error:#}"),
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
        let wait = async {
            loop {
                {
                    let current = *progress.borrow_and_update();
                    if current.made.is_some_and(|made| made >= segment) {
                        return Wait::Made;
                    }
                    if current.has_ended {
                        return Wait::RunEnded;
                    }
                }
                if progress.changed().await.is_err() {
                    return Wait::RunEnded;
                }
            }
        };
        time::timeout(timeout, wait).await.unwrap_or(Wait::TimedOut)
    }
}

/// Runs ffmpeg on one frame of the file, and moves the header it writes into the stream's folder.
async fn write_header(plan: &RunPlan, folder: &Path) -> anyhow::Result<()> {
    // One frame is enough for the header, which says what the stream holds, not what's in it
    let frames = match plan.output {
        RunOutput::Audio => "-frames:a",
        RunOutput::CopiedVideo { .. } | RunOutput::EncodedVideo(_) => "-frames:v",
    };
    let mut arguments = ffmpeg_arguments(plan, folder);
    let output_start = arguments
        .iter()
        .position(|argument| argument == "-f")
        .unwrap_or(arguments.len());
    arguments.splice(
        output_start..output_start,
        [frames.to_owned(), "1".to_owned()],
    );

    let ffmpeg = Command::new("ffmpeg")
        .args(&arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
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
        &folder.join(INIT_FILE_NAME),
        &plan.stream_folder.join(INIT_FILE_NAME),
    )
    .await
}

impl RunPlan {
    /// Returns the first segment the run keeps: the one asked for, as it throws away the segment it
    /// starts one earlier on.
    const fn kept_segment(&self) -> usize {
        if self.first_segment == 0 {
            0
        } else {
            self.first_segment + 1
        }
    }

    /// Returns when the run starts reading the file, in seconds from its first frame: the start of
    /// its first segment, which is a Keyframe.
    fn start_time(&self) -> f64 {
        self.segments.start(self.first_segment).unwrap_or_default()
    }

    /// Returns where ffmpeg cuts the segments, in seconds from the run's start: it counts its
    /// times from the first frame it reads.
    fn cut_times(&self) -> Vec<f64> {
        let start = self.start_time();
        (self.first_segment + 1..self.segments.count())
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
    let result = read_segments(plan, &folder, progress).await;
    // Whatever happened, what ffmpeg wrote is either in the stream's folder or of no use
    let _ = tokio::fs::remove_dir_all(&folder).await;
    result
}

/// Starts ffmpeg, then moves in each segment as it names it on its output.
async fn read_segments(
    plan: &RunPlan,
    folder: &Path,
    progress: &watch::Sender<RunProgress>,
) -> anyhow::Result<()> {
    let arguments = ffmpeg_arguments(plan, folder);
    let mut ffmpeg = Command::new("ffmpeg")
        .args(&arguments)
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
            Ok(Ok(None)) => break "ffmpeg",
            Ok(Err(error)) => return Err(error).context("failed to read what ffmpeg finished"),
            Err(_) => break "silence",
        };

        let Some(number) = segment_number(&line) else {
            continue;
        };
        if number >= plan.kept_segment() {
            move_in(plan, folder, number).await?;
            made += 1;
            progress.send_modify(|progress| progress.made = Some(number));
        }
        if number >= plan.last_segment {
            break "plan";
        }
    };

    let failure = stop(&mut ffmpeg, stopped_by).await;
    let span = tracing::Span::current();
    span.record("playback.run.segments_made", made);
    span.record("playback.run.stopped_by", stopped_by);

    if stopped_by == "silence" {
        tracing::event!(
            name: "playback.run.stalled",
            Level::WARN,
            playback.stream.kind = plan.kind,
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
/// server stops once it has its segments isn't a failure.
async fn stop(ffmpeg: &mut Child, stopped_by: &str) -> Option<String> {
    if stopped_by == "ffmpeg" {
        let status = ffmpeg.wait().await.ok()?;
        return (!status.success()).then(|| format!("exited with {status}"));
    }

    let _ = ffmpeg.kill().await;
    (stopped_by == "silence").then(|| "made no segment for 20 seconds".to_owned())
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
    let header = plan.stream_folder.join(INIT_FILE_NAME);
    if !tokio::fs::try_exists(&header).await.unwrap_or(false) {
        let _ = move_file(&folder.join(INIT_FILE_NAME), &header).await;
    }

    let name = super::stream_path::segment_file_name(number);
    move_file(&folder.join(&name), &plan.stream_folder.join(&name))
        .await
        .with_context(|| format!("failed to keep the segment {name}"))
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
    format!("{}", RUNS.fetch_add(1, Ordering::Relaxed))
}

/// Returns the number of the segment ffmpeg named, such as 12 for `12.m4s`.
fn segment_number(line: &str) -> Option<usize> {
    let name = line.trim().rsplit('/').next()?;
    name.strip_suffix(".m4s")?.parse().ok()
}

/// Returns the last lines ffmpeg wrote about an error.
async fn last_error_lines(errors: tokio::process::ChildStderr) -> String {
    let mut lines = BufReader::new(errors).lines();
    let mut last = Vec::new();
    while let Ok(Some(line)) = lines.next_line().await {
        last.push(line);
        if last.len() > ERROR_LINES {
            last.remove(0);
        }
    }
    last.join("; ")
}

/// Returns ffmpeg's arguments: it reads the file from the run's first segment, cuts the stream on
/// the Keyframes the playlists list, and names each segment it finishes on its output.
fn ffmpeg_arguments(plan: &RunPlan, folder: &Path) -> Vec<String> {
    let start = plan.start_time();
    let cuts = plan.cut_times();
    let mut arguments = vec![
        "-nostdin".to_owned(),
        "-hide_banner".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
        "-y".to_owned(),
        // Times counted from the file's first frame, as the Keyframes are: a file that starts at
        // 1000 seconds, such as one cut out of a recording, would otherwise be cut elsewhere than
        // its playlists say. Keeping them makes the segments of every run one timeline
        "-copyts".to_owned(),
        "-start_at_zero".to_owned(),
        "-ss".to_owned(),
        seconds(start),
        "-i".to_owned(),
        plan.file.to_string_lossy().into_owned(),
        "-map".to_owned(),
        format!("0:{}", plan.stream_index),
    ];
    arguments.extend(output_arguments(plan, start));

    arguments.extend(
        [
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
        ]
        .map(ToOwned::to_owned),
    );
    arguments.push(seconds(CUT_MARGIN));
    // Added to the segments' times, not to the cuts, which stay where the playlists say
    arguments.push("-initial_offset".to_owned());
    arguments.push(seconds(STREAM_TIME_OFFSET));
    arguments.push("-segment_times".to_owned());
    arguments.push(
        cuts.iter()
            .map(|cut| seconds(*cut))
            .collect::<Vec<_>>()
            .join(","),
    );
    arguments.push("-segment_start_number".to_owned());
    arguments.push(plan.first_segment.to_string());
    arguments.push("-segment_header_filename".to_owned());
    arguments.push(folder.join(INIT_FILE_NAME).to_string_lossy().into_owned());
    arguments.push(folder.join("%d.m4s").to_string_lossy().into_owned());
    arguments
}

/// Returns what ffmpeg makes of the track: the video copied or re-encoded, or the audio in stereo
/// AAC.
fn output_arguments(plan: &RunPlan, start: f64) -> Vec<String> {
    match &plan.output {
        RunOutput::CopiedVideo { codec } => {
            let mut arguments = vec!["-c:v".to_owned(), "copy".to_owned()];
            // Apple devices only play HEVC in fMP4 under this tag
            if codec == "hevc" {
                arguments.extend(["-tag:v".to_owned(), "hvc1".to_owned()]);
            }
            // Drops the frames shown before the run's first segment, which a file indexes after
            // its Keyframe: without them, ffmpeg counts its cuts from the right frame
            arguments.push("-bsf:v".to_owned());
            arguments.push(format!(
                "noise=drop='lt(pts*tb\\,{})'",
                seconds(start - CUT_MARGIN),
            ));
            arguments
        }
        RunOutput::EncodedVideo(VideoOutput::Encode {
            width,
            height,
            bit_rate,
            level,
        }) => {
            // Every segment starts on a keyframe, at the times the playlists list
            let keyframes = (plan.first_segment..=plan.last_segment + 1)
                .filter_map(|number| plan.segments.start(number))
                .map(seconds)
                .collect::<Vec<_>>()
                .join(",");
            vec![
                "-vf".to_owned(),
                format!("scale={width}:{height},format=yuv420p,setsar=1"),
                "-c:v".to_owned(),
                "libx264".to_owned(),
                "-preset".to_owned(),
                "veryfast".to_owned(),
                "-profile:v".to_owned(),
                "high".to_owned(),
                "-level:v".to_owned(),
                level.to_string(),
                "-b:v".to_owned(),
                bit_rate.to_string(),
                "-maxrate".to_owned(),
                (bit_rate * 6 / 5).to_string(),
                "-bufsize".to_owned(),
                (bit_rate * 2).to_string(),
                "-force_key_frames".to_owned(),
                keyframes,
            ]
        }
        // A Quality the Qualities never ask for, which would make a stream nobody can play
        RunOutput::EncodedVideo(VideoOutput::Copy) => vec!["-c:v".to_owned(), "copy".to_owned()],
        // The audio of a run starts on the frame of the file that holds its first segment's start,
        // so two runs can differ by one frame of the file's audio, which players stitch over
        RunOutput::Audio => vec![
            "-ar".to_owned(),
            AUDIO_SAMPLE_RATE.to_string(),
            "-c:a".to_owned(),
            "aac".to_owned(),
            "-ac".to_owned(),
            "2".to_owned(),
            "-b:a".to_owned(),
            super::qualities::AUDIO_BIT_RATE.to_string(),
        ],
    }
}

/// Returns the time in seconds, as ffmpeg's options take it.
fn seconds(time: f64) -> String {
    format!("{time:.6}")
}

/// The attributes of a run's metrics: what its stream makes.
pub(super) fn kind_attributes(kind: &'static str) -> [KeyValue; 1] {
    [KeyValue::new("playback.stream.kind", kind)]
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

    /// The plan of a run that makes this segment of a video cut here, as `Stream::plan` builds it.
    fn plan_of(segments: Segments, segment: usize, output: RunOutput) -> RunPlan {
        RunPlan {
            file: PathBuf::from("/movies/film.mkv"),
            stream_index: 0,
            output,
            first_segment: segment.saturating_sub(1),
            last_segment: segments.last_in_run(segment),
            segments,
            runs_folder: PathBuf::from("/cache/runs"),
            stream_folder: PathBuf::from("/cache/stream"),
            kind: "original",
            shutdown: CancellationToken::new(),
        }
    }

    #[test]
    fn keeps_every_segment_after_the_one_it_starts_on() {
        let from_start = plan(0, RunOutput::Audio);
        assert_eq!(from_start.kept_segment(), 0);

        let after_a_seek = plan(6, RunOutput::Audio);
        assert_eq!(after_a_seek.first_segment, 5);
        assert_eq!(after_a_seek.kept_segment(), 6);
    }

    #[test]
    fn makes_the_segment_it_was_asked_for_after_a_longer_one() {
        // A video whose first Keyframes are 3 minutes apart, so its first segment is a run of its
        // own: the run of the second one still makes it
        let segments = Segments::of_keyframes(&[0.0, 180.0, 186.0], Duration::from_secs(200));

        let plan = plan_of(segments, 1, RunOutput::Audio);

        assert!(plan.last_segment >= 1, "{} is segment 1", plan.last_segment);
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
    fn reads_the_segments_ffmpeg_names() {
        assert_eq!(segment_number("/cache/runs/a/12.m4s"), Some(12));
        assert_eq!(segment_number("12.m4s"), Some(12));
        assert_eq!(segment_number("init.mp4"), None);
    }
}
