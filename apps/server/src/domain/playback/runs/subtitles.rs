//! Converts one 2-minute stretch of a Text Track into a WebVTT segment, from the video or its
//! Subtitle File, keeping the cues' own times.
//!
//! A cue belongs to the one segment it starts in, whole, even when it ends after that segment:
//! players show it until its end. HLS also allows the cue in every segment it crosses, but
//! Android's player then shows it twice.
//!
//! Accepted limit: after a seek just past a cut, a cue that began before it may not show, as the
//! player may not load the segment that holds it.

use std::{ffi::OsString, fmt::Write, ops::Range, path::Path, process::Stdio};

use anyhow::Context;
use tokio::process::Command;

use crate::domain::{
    accounts::preferences::TrackLanguage, library::tracks::languages::same_language,
};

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

impl SubtitleStretch<'_> {
    /// Returns when the stretch's cues start, in whole milliseconds as WebVTT writes them, so that
    /// each cue around a cut is in one segment only.
    fn cue_starts(&self) -> Range<u64> {
        whole_milliseconds(self.start)..whole_milliseconds(self.end)
    }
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
    Ok(webvtt_segment(
        &cues,
        &stretch.cue_starts(),
        stretch.time_offset,
    ))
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
            .find(|candidate| same_language(tag, candidate.code()))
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

/// Returns ffmpeg's arguments: it seeks to the stretch's start in the video or the Subtitle File,
/// and writes the Text Track's cues as WebVTT until the stretch's end.
///
/// ffmpeg can also write some cues that start before the stretch, as it seeks to a Keyframe.
///
/// `-to` stops it at the segment's end, counted in the file's own times, which `-copyts` keeps: an
/// output `-t` counts from zero, so it would leave every segment after the first without cues.
fn conversion_arguments(
    stretch: &SubtitleStretch<'_>,
    output: &Path,
    charset: Option<&str>,
) -> Vec<OsString> {
    let cue_starts = stretch.cue_starts();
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
    // Even a seek to 0 skips what an MKV holds before its first Keyframe
    if cue_starts.start > 0 {
        conversion.push("-ss".into());
        conversion.push(format!("{}ms", cue_starts.start).into());
    }
    conversion.push("-i".into());
    conversion.push(stretch.file.as_os_str().to_os_string());
    conversion.push("-map".into());
    conversion.push(format!("0:{}", stretch.stream_index).into());
    conversion.push("-to".into());
    conversion.push(format!("{}ms", cue_starts.end).into());
    // Else ffmpeg moves every cue forward when one starts before 0, as in a video cut without encoding
    conversion.extend(["-avoid_negative_ts", "disabled"].map(OsString::from));
    // Styles and positions are dropped: subtitles show as plain text
    conversion.extend(["-c:s", "webvtt", "-f", "webvtt"].map(OsString::from));
    conversion.push(output.as_os_str().to_os_string());
    conversion
}

/// Returns the WebVTT segment a player reads: the converted cues that start within `cue_starts`, in
/// milliseconds, under the timestamp map that ties their times to the video's, which Apple requires.
///
/// The cues keep the file's own times, which the video's segments sit `time_offset` seconds ahead
/// of, so the map holds that offset.
///
/// Each cue is identified by its start and its place among those that start then, which are the
/// same in every Quality. hls.js tells by it the cues it already shows when it loads a segment
/// again: without one, it compares their times, which change a little with the Quality, and shows
/// them twice.
fn webvtt_segment(converted: &str, cue_starts: &Range<u64>, time_offset: f64) -> String {
    let mut segment = format!(
        "WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:{:.0},LOCAL:00:00:00.000\n",
        time_offset * TIMESTAMP_CLOCK_RATE,
    );

    // The segment has its own header, with the timestamp map
    let blocks = converted
        .strip_prefix("WEBVTT\n")
        .unwrap_or(converted)
        .split("\n\n")
        .map(|block| block.trim_matches('\n'));

    // ffmpeg writes the cues in the order they start, so those that start together are neighbors
    let mut previous_start = None;
    let mut place = 0;
    for block in blocks {
        // An empty line inside a cue's text leaves a block without times, which players ignore
        let Some(start) = cue_start(block) else {
            continue;
        };
        if !cue_starts.contains(&start) {
            continue;
        }

        place = if previous_start == Some(start) {
            place + 1
        } else {
            0
        };
        previous_start = Some(start);
        write!(segment, "\n{start}-{place}\n{block}\n").expect("writing to a String never fails");
    }

    segment
}

/// Returns when a cue ffmpeg wrote starts, in milliseconds, from its first line, such as
/// `01:02:03.450 --> 01:02:05.000`, or None when the block isn't a cue.
fn cue_start(block: &str) -> Option<u64> {
    let (start, _end) = block.lines().next()?.split_once(" --> ")?;
    let (clock, milliseconds) = start.split_once('.')?;

    // ffmpeg leaves the hours out in the first one
    let mut seconds = 0;
    for part in clock.split(':') {
        seconds = seconds * 60 + part.parse::<u64>().ok()?;
    }

    Some(seconds * 1000 + milliseconds.parse::<u64>().ok()?)
}

/// Returns the time, given in seconds, in whole milliseconds.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a time in a video is never negative, and far below the most a u64 holds"
)]
fn whole_milliseconds(seconds: f64) -> u64 {
    (seconds * 1000.0).round() as u64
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

    /// Returns the value written after the flag, such as `240000ms` for `-to`.
    fn value_of(arguments: &[String], flag: &str) -> Option<String> {
        let written = arguments.iter().position(|argument| argument == flag)?;
        arguments.get(written + 1).cloned()
    }

    /// A line across the first cut, one just before it, two that start together at the cut, one
    /// across the second cut, then one in the third segment.
    const LINES_AROUND_CUTS: &str = "\
        1\n00:01:40,000 --> 00:02:04,480\nAcross the cut\n\n\
        2\n00:01:58,500 --> 00:01:59,480\nBefore the cut\n\n\
        3\n00:02:00,000 --> 00:02:01,000\nAt the cut\n\n\
        4\n00:02:00,000 --> 00:02:03,000\nAlso at the cut\n\n\
        5\n00:03:59,000 --> 00:04:03,000\nAcross the second cut\n\n\
        6\n00:04:30,000 --> 00:04:31,000\nLate\n";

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

    /// Returns the cues that a player reads from the stretch of the Text Track, line by line, without
    /// their identifiers.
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
    async fn puts_each_line_in_the_segment_it_starts_in() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("lines.srt"), LINES_AROUND_CUTS).unwrap();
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

            let expected_first = [
                "01:40.000 --> 02:04.480",
                "Across the cut",
                "01:58.500 --> 01:59.480",
                "Before the cut",
            ];
            let expected_second = [
                "02:00.000 --> 02:01.000",
                "At the cut",
                "02:00.000 --> 02:03.000",
                "Also at the cut",
                "03:59.000 --> 04:03.000",
                "Across the second cut",
            ];
            assert_eq!(first, expected_first, "{name}");
            assert_eq!(second, expected_second, "{name}");
            assert_eq!(third, ["04:30.000 --> 04:31.000", "Late"], "{name}");
        }
    }

    #[tokio::test]
    async fn puts_each_line_of_an_mp4_in_the_segment_it_starts_in() {
        let folder = tempfile::tempdir().unwrap();
        // An MP4 holds one line at a time, so none shows over another
        let lines = "1\n00:01:54,000 --> 00:01:56,480\nBefore the cut\n\n\
                     2\n00:01:57,000 --> 00:01:59,500\nAlso before the cut\n\n\
                     3\n00:02:00,000 --> 00:02:01,000\nAt the cut\n\n\
                     4\n00:03:58,000 --> 00:04:03,000\nAcross the second cut\n";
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
            "02:00.000 --> 02:01.000",
            "At the cut",
            "03:58.000 --> 04:03.000",
            "Across the second cut",
        ];
        assert_eq!(second, expected_second);
        assert_eq!(third, Vec::<String>::new());
    }

    #[tokio::test]
    async fn keeps_a_line_that_starts_before_the_first_keyframe() {
        let folder = tempfile::tempdir().unwrap();
        let line = "1\n00:00:00,500 --> 00:00:05,000\nBefore the picture\n";
        std::fs::write(folder.path().join("line.srt"), line).unwrap();
        // The sound starts 2 seconds before the picture
        run_ffmpeg(
            folder.path(),
            "-f lavfi -i sine=duration=10 -itsoffset 2 -f lavfi \
             -i testsrc2=size=64x48:rate=10:duration=8 -i line.srt -map 1 -map 0 -map 2 \
             -c:v mpeg4 -c:a aac -c:s srt -cluster_time_limit 200 video.mkv",
        );

        let first = converted_lines(&folder.path().join("video.mkv"), 2, 0.0, 120.0).await;

        assert_eq!(first, ["00:00.500 --> 00:05.000", "Before the picture"]);
    }

    #[tokio::test]
    async fn keeps_the_times_of_a_video_whose_first_line_starts_before_it() {
        let folder = tempfile::tempdir().unwrap();
        let lines = "1\n00:00:00,000 --> 00:00:03,000\nCut with the beginning\n\n\
                     2\n00:02:01,500 --> 00:02:03,000\nBefore the cut once trimmed\n";
        std::fs::write(folder.path().join("lines.srt"), lines).unwrap();
        run_ffmpeg(
            folder.path(),
            "-f lavfi -i testsrc2=size=64x48:rate=10:duration=130 -i lines.srt -map 0 -map 1 \
             -c:v mpeg4 -g 100 -c:s mov_text whole.mp4",
        );
        // Without encoding, ffmpeg keeps the first line, 3 seconds long, before the new beginning, and
        // moves the next one back as much
        run_ffmpeg(
            folder.path(),
            "-ss 1.35 -i whole.mp4 -map 0 -c copy trimmed.mp4",
        );
        let file = folder.path().join("trimmed.mp4");

        let first = converted_lines(&file, 1, 0.0, 120.0).await;
        let second = converted_lines(&file, 1, 120.0, 130.0).await;

        assert_eq!(first.len(), 2, "{first:?}");
        assert!(first[0].starts_with("01:58.500 --> "), "{first:?}");
        assert_eq!(first[1], "Before the cut once trimmed");
        assert_eq!(second, Vec::<String>::new());
    }

    #[test]
    fn reads_the_text_track_from_the_stretchs_start_to_its_end() {
        let stretch = stretch(120.0, 240.0);

        let arguments = written(&conversion_arguments(
            &stretch,
            Path::new("/cache/cues.vtt"),
            None,
        ));

        assert_eq!(value_of(&arguments, "-ss").as_deref(), Some("120000ms"));
        assert_eq!(value_of(&arguments, "-to").as_deref(), Some("240000ms"));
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

        let segment = webvtt_segment(converted, &(0..120_000), 10.0);

        assert_eq!(
            segment,
            "WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:900000,LOCAL:00:00:00.000\n\n\
             2250-0\n00:02.250 --> 00:05.500\nThis blade has a dark past.\n",
        );
    }

    #[test]
    fn keeps_the_cues_that_start_in_the_stretch() {
        let is_kept = |times: &str| {
            let converted = format!("WEBVTT\n\n{times}\nA line\n");
            webvtt_segment(&converted, &(120_042..240_042), 10.0).contains(times)
        };

        // One that ends before the stretch, one across its start, and one that starts just before
        assert!(!is_kept("01:58.000 --> 01:59.000"));
        assert!(!is_kept("01:40.000 --> 02:10.000"));
        assert!(!is_kept("02:00.041 --> 02:01.000"));
        // One exactly at its start, and one across its end
        assert!(is_kept("02:00.042 --> 02:01.000"));
        assert!(is_kept("04:00.041 --> 04:10.000"));
        // One exactly at its end
        assert!(!is_kept("04:00.042 --> 04:01.000"));
    }

    #[test]
    fn identifies_each_cue_the_same_way_wherever_the_text_track_is_cut() {
        let converted = "WEBVTT\n\n02:02.000 --> 02:03.000\nYes.\n\n\
                         02:02.000 --> 02:03.000\nYes.\n\n\
                         01:02:03.450 --> 01:02:04.000\nNo.\n";

        for cue_starts in [120_000..4_000_000, 121_958..3_800_000] {
            let segment = webvtt_segment(converted, &cue_starts, 10.0);

            assert_eq!(
                segment,
                "WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:900000,LOCAL:00:00:00.000\n\n\
                 122000-0\n02:02.000 --> 02:03.000\nYes.\n\n\
                 122000-1\n02:02.000 --> 02:03.000\nYes.\n\n\
                 3723450-0\n01:02:03.450 --> 01:02:04.000\nNo.\n",
            );
        }
    }

    #[test]
    fn leaves_out_the_text_after_an_empty_line() {
        let converted = "WEBVTT\n\n00:02.250 --> 00:05.500\nFirst.\n\nHere --> there.\n";

        let segment = webvtt_segment(converted, &(0..120_000), 10.0);

        assert!(segment.ends_with("\nFirst.\n"), "{segment}");
    }

    #[test]
    fn writes_a_segment_without_cues_for_a_stretch_without_any() {
        let segment = webvtt_segment("WEBVTT\n", &(0..120_000), 10.0);

        assert_eq!(
            segment,
            "WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:900000,LOCAL:00:00:00.000\n",
        );
    }
}
