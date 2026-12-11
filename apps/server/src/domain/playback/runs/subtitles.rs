//! The ffmpeg run that makes a subtitle segment: it converts the segment's 2 minutes of a Text
//! Track to WebVTT, from the video or its Subtitle File, and keeps the cues' own times.
//!
//! Text keeps no state from one segment to the next, so the run reads nothing earlier and makes
//! its one segment, until ffmpeg exits. A stretch without cues gives a segment holding none.

use std::{ffi::OsString, path::Path, process::Stdio};

use anyhow::Context;
use tokio::{process::Command, sync::watch};

use super::{
    RunPlan, RunProgress, STREAM_TIME_OFFSET, StoppedBy, arguments, input_arguments, move_in,
    output_arguments, report, seconds, stream_path,
};

/// How many units of its 90 kHz clock a second holds, which a WebVTT segment's timestamp map
/// counts the video's times in
const TIMESTAMP_CLOCK_RATE: f64 = 90_000.0;

/// The name ffmpeg writes the converted cues under, before the server adds their timestamp map
const CONVERTED_CUES: &str = "converted.vtt";

/// The encoding a Text Track is read in when its text isn't UTF-8, which ffmpeg refuses: what the
/// French SRTs of OpenSubtitles and Bazarr are usually written in
const FALLBACK_CHARSET: &str = "windows-1252";

/// Makes the run's one segment: it converts the segment's cues, writes them under the timestamp
/// map a player needs, and moves the segment into the stream's folder, as every run does.
pub(super) async fn make_segment(
    plan: &RunPlan,
    folder: &Path,
    progress: &watch::Sender<RunProgress>,
) -> anyhow::Result<()> {
    let converted = folder.join(CONVERTED_CUES);
    convert(plan, &converted).await?;

    let cues = tokio::fs::read_to_string(&converted)
        .await
        .context("failed to read the subtitles ffmpeg converted")?;
    let segment = stream_path::segment_path(plan.format, folder, plan.segment);
    tokio::fs::write(&segment, webvtt_segment(&cues))
        .await
        .context("failed to write a subtitle segment")?;

    move_in(plan, folder, plan.segment).await?;
    progress.send_modify(|progress| progress.made = Some(plan.segment));
    report(1, StoppedBy::Ffmpeg);
    Ok(())
}

/// Converts the segment's stretch of the Text Track, reading its text as Windows-1252 when it
/// isn't valid UTF-8, which ffmpeg refuses to convert.
///
/// A run that fails both ways reports its first error, which says what went wrong: the second only
/// says the text isn't Windows-1252 either.
async fn convert(plan: &RunPlan, output: &Path) -> anyhow::Result<()> {
    let Err(error) = convert_read_as(plan, output, None).await else {
        return Ok(());
    };

    convert_read_as(plan, output, Some(FALLBACK_CHARSET))
        .await
        .map_err(|_| error)
}

/// Runs ffmpeg over the segment's stretch of the Text Track, reading its text in this encoding, or
/// in UTF-8 when it's given none.
async fn convert_read_as(
    plan: &RunPlan,
    output: &Path,
    charset: Option<&str>,
) -> anyhow::Result<()> {
    let ffmpeg = Command::new("ffmpeg")
        .args(conversion_arguments(plan, output, charset))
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

/// Returns ffmpeg's arguments: it reads the segment's 2 minutes of the Text Track, from the video
/// or its Subtitle File, and writes them as WebVTT.
///
/// `-to` stops it at the segment's end, counted in the file's own times, which `-copyts` keeps: an
/// output `-t` counts from zero, so it would leave every segment after the first without cues.
fn conversion_arguments(plan: &RunPlan, output: &Path, charset: Option<&str>) -> Vec<OsString> {
    // The encoding of the text goes with the input it's read from
    let mut conversion = match charset {
        Some(charset) => arguments(["-sub_charenc", charset]),
        None => Vec::new(),
    };
    conversion.extend(input_arguments(plan));

    conversion.push("-to".into());
    conversion.push(seconds(plan.segments.end(plan.segment)).into());
    conversion.extend(output_arguments(plan));
    conversion.extend(arguments(["-f", "webvtt"]));
    conversion.push(output.to_path_buf().into_os_string());
    conversion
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

#[cfg(test)]
mod tests {
    use std::{path::PathBuf, time::Duration};

    use tokio_util::sync::CancellationToken;

    use super::{
        super::{RunOutput, Segments, stream_path::SegmentFormat},
        *,
    };
    use crate::domain::library::{media_files::MediaFileId, tracks::Keyframe};

    /// The plan of a run that makes this 2-minute segment of the Text Track of a 5-minute video.
    fn plan(segment: usize) -> RunPlan {
        let video = Segments::of_keyframes(
            &[Keyframe {
                time: Duration::ZERO,
                bytes: 0,
            }],
            Duration::from_secs(300),
        );
        RunPlan {
            media_file_id: MediaFileId::from_bytes(*uuid::Uuid::from_u128(1).as_bytes()),
            file: PathBuf::from("/movies/film.fr.srt"),
            stream_index: 0,
            output: RunOutput::Subtitles,
            format: SegmentFormat::WebVtt,
            segments: Segments::of_subtitles(&video),
            segment,
            runs_folder: PathBuf::from("/cache/runs"),
            stream_folder: PathBuf::from("/cache/stream"),
            shutdown: CancellationToken::new(),
        }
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
        let plan = plan(1);

        let arguments = written(&conversion_arguments(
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
        let plan = plan(0);

        let arguments = written(&conversion_arguments(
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
