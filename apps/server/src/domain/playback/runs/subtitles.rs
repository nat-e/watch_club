//! Converts one 2-minute stretch of a Text Track into a WebVTT segment, from the video or its
//! Subtitle File, keeping the cues' own times.
//!
//! Text keeps no state from one segment to the next, so each conversion reads only its own stretch
//! until ffmpeg exits. A stretch without cues gives a segment holding none.
//!
//! A cue that crosses a cut is cut there too, so each segment holds the part it plays. HLS also
//! allows the whole cue in both segments, but Android's player then shows it twice.

use std::{ffi::OsString, fmt::Write, path::Path, process::Stdio};

use anyhow::Context;
use tokio::process::Command;

use crate::domain::{accounts::preferences::TrackLanguage, playback::tracks};

/// How many units of its 90 kHz clock a second holds, which a WebVTT segment's timestamp map
/// counts the video's times in
const TIMESTAMP_CLOCK_RATE: f64 = 90_000.0;

/// How long before its stretch ffmpeg starts reading, in seconds, to find the cues that still show
/// when the stretch starts
const CUE_LOOK_BEHIND: f64 = 10.0;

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
    Ok(webvtt_segment(&cues, stretch))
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
/// or its Subtitle File, and writes them as WebVTT, without what shows outside of them.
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
    let read_from = (stretch.start - CUE_LOOK_BEHIND).max(0.0);
    conversion.push(milliseconds(read_from).into());
    conversion.push("-i".into());
    conversion.push(stretch.file.as_os_str().to_os_string());
    conversion.push("-map".into());
    conversion.push(format!("0:{}", stretch.stream_index).into());
    conversion.push("-to".into());
    conversion.push(milliseconds(stretch.end).into());
    conversion.push("-bsf:s".into());
    conversion.push(cue_trim_filter(stretch).into());
    // Styles and positions are dropped: subtitles show as plain text
    conversion.extend(["-c:s", "webvtt", "-f", "webvtt"].map(OsString::from));
    conversion.push(output.as_os_str().to_os_string());
    conversion
}

/// Returns the ffmpeg filter that drops the cues that end before the stretch starts, and trims
/// those that cross its start or its end.
fn cue_trim_filter(stretch: &SubtitleStretch<'_>) -> String {
    let start = milliseconds(stretch.start);
    let end = milliseconds(stretch.end);
    format!(
        "noise=drop='lte((pts+duration)*tb\\,{start})',\
         setts=ts='max(PTS\\,{start}/TB)'\
         :duration='min(PTS+DURATION\\,{end}/TB)-max(PTS\\,{start}/TB)'",
    )
}

/// Returns the time in seconds, rounded to a millisecond as WebVTT writes it, so that the two
/// parts of a cue cut there meet.
fn milliseconds(time: f64) -> String {
    format!("{time:.3}")
}

/// Returns the WebVTT segment a player reads: the cues ffmpeg converted, under the header and the
/// timestamp map that ties their times to the video's, which Apple requires.
///
/// The cues keep the file's own times, which the video's segments sit `time_offset` ahead of, so
/// the map holds that offset. ffmpeg writes its own `WEBVTT` line first, which this one replaces.
///
/// Each cue has an identifier of its own in the Text Track. hls.js tells by it the cues it already
/// shows when it loads a segment again: without one, it compares their times, which change a
/// little with the Quality, and shows them twice.
fn webvtt_segment(converted: &str, stretch: &SubtitleStretch<'_>) -> String {
    let mut segment = format!(
        "WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:{:.0},LOCAL:00:00:00.000\n",
        stretch.time_offset * TIMESTAMP_CLOCK_RATE,
    );

    // Players ignore a block without times, which an empty line inside a cue's text leaves
    let cues = converted
        .split("\n\n")
        .map(|block| block.trim_matches('\n'))
        .filter(|block| {
            block
                .lines()
                .next()
                .is_some_and(|line| line.contains(" --> "))
        });
    let segment_start = milliseconds(stretch.start);
    for (number, cue) in cues.enumerate() {
        write!(segment, "\n{segment_start}-{number}\n{cue}\n")
            .expect("writing to a String never fails");
    }

    segment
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

    /// A line in the middle of the first 2 minutes, one that ends just before the cut, one across
    /// it with a short one shown over it, then one in the third segment.
    const LINES_AROUND_A_CUT: &str = "\
        1\n00:01:00,000 --> 00:01:02,000\nFar from the cut\n\n\
        2\n00:01:57,000 --> 00:02:04,480\nAcross the cut\n\n\
        3\n00:01:58,500 --> 00:01:59,480\nBefore the cut\n\n\
        4\n00:04:30,000 --> 00:04:31,000\nLate\n";

    /// Runs ffmpeg with these arguments, separated by spaces, inside the folder.
    fn run_ffmpeg(folder: &Path, arguments: &str) {
        let output = std::process::Command::new("ffmpeg")
            .args(["-nostdin", "-loglevel", "error", "-y"])
            .args(arguments.split(' '))
            .current_dir(folder)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "ffmpeg {arguments}: {}",
            String::from_utf8_lossy(&output.stderr),
        );
    }

    /// Returns the times and the text of the cues that a player reads from the stretch of the Text
    /// Track, line by line, without their identifiers.
    async fn converted_lines(file: &Path, stream_index: i32, start: f64, end: f64) -> Vec<String> {
        let folder = tempfile::tempdir().unwrap();
        let stretch = SubtitleStretch {
            file,
            stream_index,
            ..stretch(start, end)
        };

        let segment = convert(&stretch, folder.path()).await.unwrap();

        segment
            .split("\n\n")
            .skip(1)
            .flat_map(|cue| cue.lines().skip(1))
            .map(str::to_owned)
            .collect()
    }

    #[tokio::test]
    async fn shows_each_line_once_around_a_cut() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("lines.srt"), LINES_AROUND_A_CUT).unwrap();
        run_ffmpeg(folder.path(), "-i lines.srt lines.ass");
        run_ffmpeg(folder.path(), "-i lines.srt lines.vtt");
        // Its Keyframes, 7 seconds apart, don't fall on the cut, so ffmpeg reads from before it
        run_ffmpeg(
            folder.path(),
            "-f lavfi -i testsrc2=size=64x48:rate=1:duration=300 -c:v mpeg4 -g 7 video.mkv",
        );
        for codec in ["srt", "ass", "webvtt"] {
            run_ffmpeg(
                folder.path(),
                &format!(
                    "-i video.mkv -i lines.srt -map 0 -map 1 -c:v copy -c:s {codec} {codec}.mkv"
                ),
            );
        }

        for (name, stream_index) in [
            ("lines.srt", 0),
            ("lines.ass", 0),
            ("lines.vtt", 0),
            ("srt.mkv", 1),
            ("ass.mkv", 1),
            ("webvtt.mkv", 1),
        ] {
            let file = folder.path().join(name);

            let first = converted_lines(&file, stream_index, 0.0, 120.0).await;
            let second = converted_lines(&file, stream_index, 120.0, 240.0).await;
            let third = converted_lines(&file, stream_index, 240.0, 300.0).await;

            // The line across the cut is in both segments, each with the part it plays
            let expected_first = [
                "01:00.000 --> 01:02.000",
                "Far from the cut",
                "01:57.000 --> 02:00.000",
                "Across the cut",
                "01:58.500 --> 01:59.480",
                "Before the cut",
            ];
            assert_eq!(first, expected_first, "{name}");
            assert_eq!(
                second,
                ["02:00.000 --> 02:04.480", "Across the cut"],
                "{name}"
            );
            assert_eq!(third, ["04:30.000 --> 04:31.000", "Late"], "{name}");
        }
    }

    #[tokio::test]
    async fn shows_each_line_of_an_mp4_once_around_a_cut() {
        let folder = tempfile::tempdir().unwrap();
        // An MP4 holds one line at a time, so none shows over another
        let lines = "1\n00:01:54,000 --> 00:01:56,480\nBefore the cut\n\n\
                     2\n00:01:57,000 --> 00:02:04,480\nAcross the cut\n\n\
                     3\n00:03:58,000 --> 00:03:59,000\nBefore the second cut\n";
        std::fs::write(folder.path().join("lines.srt"), lines).unwrap();
        run_ffmpeg(
            folder.path(),
            "-f lavfi -i testsrc2=size=64x48:rate=1:duration=300 -i lines.srt -map 0 -map 1 \
             -c:v mpeg4 -g 7 -c:s mov_text video.mp4",
        );
        let file = folder.path().join("video.mp4");

        let second = converted_lines(&file, 1, 120.0, 240.0).await;
        let third = converted_lines(&file, 1, 240.0, 300.0).await;

        let expected_second = [
            "02:00.000 --> 02:04.480",
            "Across the cut",
            "03:58.000 --> 03:59.000",
            "Before the second cut",
        ];
        assert_eq!(second, expected_second);
        assert_eq!(third, Vec::<String>::new());
    }

    #[tokio::test]
    async fn joins_both_parts_of_a_line_cut_between_two_milliseconds() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("lines.srt");
        std::fs::write(&file, "1\n00:01:58,000 --> 00:02:03,000\nAcross the cut\n").unwrap();
        // The cut of a 24 fps video whose first frame comes a frame after its start
        let cut = 120.0 + 1.0 / 24.0;

        let first = converted_lines(&file, 0, 0.0, cut).await;
        let second = converted_lines(&file, 0, cut, 240.0).await;

        assert_eq!(first, ["01:58.000 --> 02:00.042", "Across the cut"]);
        assert_eq!(second, ["02:00.042 --> 02:03.000", "Across the cut"]);
    }

    #[test]
    fn reads_only_the_segments_own_stretch_of_the_text_track() {
        let stretch = stretch(120.0, 240.0);

        let arguments = written(&conversion_arguments(
            &stretch,
            Path::new("/cache/cues.vtt"),
            None,
        ));

        // The second of three 2-minute segments, read from a little before its start to its end
        assert_eq!(value_of(&arguments, "-ss").as_deref(), Some("110.000"));
        assert_eq!(value_of(&arguments, "-to").as_deref(), Some("240.000"));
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

        let segment = webvtt_segment(converted, &stretch(0.0, 120.0));

        assert_eq!(
            segment,
            "WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:900000,LOCAL:00:00:00.000\n\n\
             0.000-0\n00:02.250 --> 00:05.500\nThis blade has a dark past.\n",
        );
    }

    #[test]
    fn gives_each_cue_an_identifier_of_its_own_in_the_text_track() {
        let converted = "WEBVTT\n\n02:02.000 --> 02:03.000\nYes.\n\n\
                         02:02.000 --> 02:03.000\nYes.\n";

        let segment = webvtt_segment(converted, &stretch(120.0, 240.0));

        assert_eq!(
            segment,
            "WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:900000,LOCAL:00:00:00.000\n\n\
             120.000-0\n02:02.000 --> 02:03.000\nYes.\n\n\
             120.000-1\n02:02.000 --> 02:03.000\nYes.\n",
        );
    }

    #[test]
    fn writes_a_segment_without_cues_for_a_stretch_without_any() {
        let segment = webvtt_segment("WEBVTT\n", &stretch(0.0, 120.0));

        assert_eq!(
            segment,
            "WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:900000,LOCAL:00:00:00.000\n",
        );
    }
}
