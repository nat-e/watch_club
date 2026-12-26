//! Converts one 2-minute stretch of a Text Track into a WebVTT segment, from the video or its
//! Subtitle File, keeping the cues' own times.
//!
//! Text keeps no state from one segment to the next, so each conversion reads only its own stretch
//! until ffmpeg exits. A stretch without cues gives a segment holding none.

use std::{ffi::OsString, path::Path, process::Stdio};

use anyhow::Context;
use tokio::process::Command;

use crate::domain::{accounts::preferences::TrackLanguage, playback::tracks};

/// How many units of its 90 kHz clock a second holds, which a WebVTT segment's timestamp map
/// counts the video's times in
const TIMESTAMP_CLOCK_RATE: f64 = 90_000.0;

/// The name ffmpeg writes the converted cues under, before the server adds their timestamp map
const CONVERTED_CUES: &str = "converted.vtt";

/// One stretch of a Text Track to convert into a WebVTT segment.
pub(super) struct SubtitleStretch<'a> {
    /// The video, or the Subtitle File the Text Track is in
    pub(super) file: &'a Path,
    /// The track's place among the file's streams
    pub(super) stream_index: i32,
    /// The track's language as a BCP 47 tag, when its file says it
    pub(super) language: Option<&'a str>,
    /// When the stretch starts and ends, in seconds from the file's first frame
    pub(super) start: f64,
    pub(super) end: f64,
    /// How far the video's segments sit ahead of the file's own times, in seconds
    pub(super) time_offset: f64,
}

/// Converts the stretch of the Text Track into the text of a WebVTT segment, with the timestamp
/// map a player needs.
///
/// Writes ffmpeg's temporary output inside `work_folder`. Reads the text in the usual
/// encoding of its language when ffmpeg refuses it as UTF-8.
pub(super) async fn convert(
    stretch: &SubtitleStretch<'_>,
    work_folder: &Path,
) -> anyhow::Result<String> {
    let converted = work_folder.join(CONVERTED_CUES);
    convert_with_fallback(stretch, &converted).await?;

    let cues = tokio::fs::read_to_string(&converted)
        .await
        .context("failed to read the subtitles ffmpeg converted")?;
    Ok(webvtt_segment(&cues, stretch.time_offset))
}

/// Converts the stretch, reading its text in its language's `fallback_charset` when it isn't valid
/// UTF-8, which ffmpeg refuses to convert.
///
/// A conversion that fails both ways reports its first error, which says what went wrong: the
/// second only says the text isn't in the other encoding either.
async fn convert_with_fallback(stretch: &SubtitleStretch<'_>, output: &Path) -> anyhow::Result<()> {
    let Err(error) = convert_read_as(stretch, output, None).await else {
        return Ok(());
    };

    convert_read_as(stretch, output, Some(fallback_charset(stretch.language)))
        .await
        .map_err(|_| error)
}

/// Returns the encoding a Text Track in this language is read in when its text isn't UTF-8: what
/// the SRTs of OpenSubtitles and Bazarr in this language are usually written in.
fn fallback_charset(language: Option<&str>) -> &'static str {
    let track_language = language.and_then(|tag| {
        TrackLanguage::ALL
            .into_iter()
            .find(|candidate| tracks::same_language(tag, candidate.code()))
    });

    match track_language {
        Some(TrackLanguage::Pl) => "windows-1250",
        Some(TrackLanguage::En | TrackLanguage::Fr) | None => "windows-1252",
    }
}

/// Runs ffmpeg over the stretch of the Text Track, reading its text in this encoding, or in UTF-8
/// when it's given none.
async fn convert_read_as(
    stretch: &SubtitleStretch<'_>,
    output: &Path,
    charset: Option<&str>,
) -> anyhow::Result<()> {
    let ffmpeg = Command::new("ffmpeg")
        .args(conversion_arguments(stretch, output, charset))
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
fn conversion_arguments(
    stretch: &SubtitleStretch<'_>,
    output: &Path,
    charset: Option<&str>,
) -> Vec<OsString> {
    let mut conversion = Vec::new();
    // The encoding of the text goes with the input it's read from
    if let Some(charset) = charset {
        conversion.extend(["-sub_charenc", charset].map(OsString::from));
    }
    conversion.extend(
        [
            "-nostdin",
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-copyts",
            "-start_at_zero",
        ]
        .map(OsString::from),
    );
    conversion.push("-ss".into());
    conversion.push(format!("{:.6}", stretch.start).into());
    conversion.push("-i".into());
    conversion.push(stretch.file.as_os_str().to_os_string());
    conversion.push("-map".into());
    conversion.push(format!("0:{}", stretch.stream_index).into());
    conversion.push("-to".into());
    conversion.push(format!("{:.6}", stretch.end).into());
    // Styles and positions are dropped: subtitles show as plain text
    conversion.extend(["-c:s", "webvtt", "-f", "webvtt"].map(OsString::from));
    conversion.push(output.as_os_str().to_os_string());
    conversion
}

/// Returns the WebVTT segment a player reads: the cues ffmpeg converted, under the header and the
/// timestamp map that ties their times to the video's, which Apple requires.
///
/// The cues keep the file's own times, which the video's segments sit `time_offset` ahead of, so
/// the map holds that offset. ffmpeg writes its own `WEBVTT` line first, which this one replaces.
fn webvtt_segment(converted: &str, time_offset: f64) -> String {
    let cues = converted
        .trim_start_matches('\u{feff}')
        .split_once('\n')
        .map_or("", |(_webvtt_line, cues)| cues.trim_start());

    format!(
        "WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:{:.0},LOCAL:00:00:00.000\n\n{cues}",
        time_offset * TIMESTAMP_CLOCK_RATE,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stretch(start: f64, end: f64) -> SubtitleStretch<'static> {
        SubtitleStretch {
            file: Path::new("/movies/film.fr.srt"),
            stream_index: 0,
            language: Some("fr"),
            start,
            end,
            time_offset: 10.0,
        }
    }

    /// The arguments of the conversion's ffmpeg, as text, which the tests read flag by flag.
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
        let stretch = stretch(120.0, 240.0);

        let arguments = written(&conversion_arguments(
            &stretch,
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
        let stretch = stretch(0.0, 120.0);

        let arguments = written(&conversion_arguments(
            &stretch,
            Path::new("/cache/cues.vtt"),
            Some("windows-1252"),
        ));

        assert_eq!(
            value_of(&arguments, "-sub_charenc").as_deref(),
            Some("windows-1252"),
        );
        // ffmpeg reads the encoding of a file as it opens it
        let charset = arguments.iter().position(|a| a == "-sub_charenc").unwrap();
        let input = arguments.iter().position(|a| a == "-i").unwrap();
        assert!(charset < input, "{arguments:?}");
    }

    #[test]
    fn falls_back_on_the_usual_encoding_of_the_language() {
        assert_eq!(fallback_charset(Some("pl")), "windows-1250");
        assert_eq!(fallback_charset(Some("pl-PL")), "windows-1250");
        assert_eq!(fallback_charset(Some("fr-CA")), "windows-1252");
        assert_eq!(fallback_charset(None), "windows-1252");
    }

    #[test]
    fn writes_the_cues_under_the_timestamp_map() {
        let converted = "WEBVTT\n\n00:02.250 --> 00:05.500\nThis blade has a dark past.\n";

        let segment = webvtt_segment(converted, 10.0);

        assert_eq!(
            segment,
            "WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:900000,LOCAL:00:00:00.000\n\n\
             00:02.250 --> 00:05.500\nThis blade has a dark past.\n",
        );
    }

    #[test]
    fn writes_a_segment_without_cues_for_a_stretch_without_any() {
        let segment = webvtt_segment("WEBVTT\n", 10.0);

        assert_eq!(
            segment,
            "WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:900000,LOCAL:00:00:00.000\n\n",
        );
    }
}
