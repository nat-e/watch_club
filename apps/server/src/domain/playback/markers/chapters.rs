//! The Markers that a video's named chapters give, such as one called "Opening Credits".

use std::{collections::HashMap, ffi::OsStr, time::Duration};

use serde::Deserialize;

use super::{
    Marker, MarkerKind,
    programs::{self, ReadError},
};
use crate::domain::library::media_files::SavedVideo;

/// The time ffprobe has to read a file's chapters
const TIMEOUT: Duration = Duration::from_mins(2);

/// What chapters of each kind are called. A title can have several of these names, such as "Title
/// Sequence & Opening Credits"
const NAMES: [(MarkerKind, &[&str]); 3] = [
    (
        MarkerKind::Intro,
        &[
            "intro",
            "introduction",
            "opening",
            "opening credit",
            "opening credits",
            "opening titles",
            "title sequence",
            "main title",
            "main titles",
            "générique de début",
            "vorspann",
        ],
    ),
    (
        MarkerKind::Recap,
        &[
            "recap",
            "previously",
            "previously on",
            "résumé",
            "récapitulatif",
        ],
    ),
    (
        MarkerKind::Credits,
        &[
            "credit",
            "credits",
            "end credit",
            "end credits",
            "closing credit",
            "closing credits",
            "end titles",
            "ending",
            "outro",
            "générique de fin",
            "abspann",
        ],
    ),
];

/// What ffprobe says of a file's chapters.
#[derive(Debug, Deserialize)]
struct Probe {
    format: Format,
    #[serde(default)]
    chapters: Vec<ProbedChapter>,
}

#[derive(Debug, Deserialize)]
struct Format {
    /// When the file's times start, in seconds, which is not 0 for one cut out of a recording
    start_time: Option<String>,
}

/// A chapter, in the file's own times, as text in seconds.
#[derive(Debug, Deserialize)]
struct ProbedChapter {
    start_time: String,
    end_time: String,
    #[serde(default)]
    tags: HashMap<String, String>,
}

impl ProbedChapter {
    /// Returns its title, whose tag some files write in capitals.
    fn title(&self) -> Option<&str> {
        self.tags
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case("title"))
            .map(|(_, title)| title.as_str())
    }
}

/// A chapter of a video, from its beginning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Chapter {
    /// None when its title says nothing of a Marker
    kind: Option<MarkerKind>,
    start: Duration,
    end: Duration,
}

/// Reads the video's chapters with ffprobe, and returns the Markers they give: at most one of each
/// kind.
pub(super) async fn read_markers(video: &SavedVideo) -> Result<Vec<Marker>, ReadError> {
    let mut arguments: Vec<&OsStr> = ["-v", "error", "-print_format", "json"]
        .into_iter()
        .chain(["-show_format", "-show_chapters"])
        .map(OsStr::new)
        .collect();
    arguments.push(video.path.as_os_str());
    let output = programs::read_output("ffprobe", &arguments, &video.path, TIMEOUT).await?;

    let probe: Probe = serde_json::from_slice(&output)
        .map_err(|error| ReadError::Unreadable(format!("ffprobe's chapters: {error}")))?;
    Ok(markers(&probe.chapters(), video.duration))
}

impl Probe {
    /// Returns the file's chapters, by start, without those before its beginning.
    fn chapters(&self) -> Vec<Chapter> {
        let file_start: f64 = self
            .format
            .start_time
            .as_deref()
            .and_then(|start| start.parse().ok())
            .unwrap_or_default();
        let from_file_start = |time: &str| -> Option<Duration> {
            let seconds = time.parse::<f64>().ok()? - file_start;
            Duration::try_from_secs_f64(seconds.max(0.0)).ok()
        };

        let mut chapters: Vec<Chapter> = self
            .chapters
            .iter()
            .filter_map(|probed| {
                Some(Chapter {
                    kind: probed.title().and_then(kind_of),
                    start: from_file_start(&probed.start_time)?,
                    end: from_file_start(&probed.end_time)?,
                })
            })
            .filter(|chapter| !chapter.end.is_zero())
            .collect();
        chapters.sort_by_key(|chapter| chapter.start);
        chapters
    }
}

/// Returns the Markers of a video of this duration from its chapters, which are by start: the first
/// plausible Intro, the first plausible Recap, then the last plausible Credits, as a file of several
/// Episodes has several of each.
fn markers(chapters: &[Chapter], duration: Duration) -> Vec<Marker> {
    // Those of one kind in a row are one Marker, such as "Opening" then "Opening Credits"
    let found: Vec<Marker> = chapters
        .chunk_by(|one, next| one.kind == next.kind)
        .filter_map(|row| {
            let (first, last) = (row.first()?, row.last()?);
            Marker::in_plausible_place(first.kind?, first.start, last.end, duration)
        })
        .collect();

    let first = |kind| found.iter().find(|marker| marker.kind == kind);
    let last = |kind| found.iter().rfind(|marker| marker.kind == kind);
    [
        first(MarkerKind::Intro),
        first(MarkerKind::Recap),
        last(MarkerKind::Credits),
    ]
    .into_iter()
    .flatten()
    .copied()
    .collect()
}

/// Returns the kind of Marker that a chapter with this title is, or None when a part of the title says
/// something else, as in "The Recap Room" or "Recap and Intro".
fn kind_of(title: &str) -> Option<MarkerKind> {
    let title = title.trim().to_lowercase();
    let names: Vec<String> = without_number(&title)
        .split([',', '&'])
        .flat_map(split_on_and)
        .filter(|name| !name.is_empty())
        .collect();
    if names.is_empty() {
        return None;
    }

    NAMES
        .iter()
        .find(|(_, known_names)| {
            names
                .iter()
                .all(|name| known_names.contains(&name.as_str()))
        })
        .map(|(kind, _)| *kind)
}

/// Returns the title without the number it starts with, such as "2. ".
fn without_number(title: &str) -> &str {
    let after_digits = title.trim_start_matches(|character: char| character.is_ascii_digit());
    match after_digits.strip_prefix('.') {
        Some(name) if after_digits.len() < title.len() => name.trim_start(),
        _ => title,
    }
}

/// Returns the names that the word "and" separates, with single spaces between their words.
fn split_on_and(names: &str) -> Vec<String> {
    let words: Vec<&str> = names.split_whitespace().collect();
    words
        .split(|word| *word == "and")
        .map(|name| name.join(" "))
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const fn seconds(count: u64) -> Duration {
        Duration::from_secs(count)
    }

    /// Returns the Markers that these chapters give a video of 1000 seconds, each with its start and
    /// end in seconds.
    fn markers_of(chapters: &[(&str, u64, u64)]) -> Vec<(MarkerKind, u64, u64)> {
        let chapters: Vec<Chapter> = chapters
            .iter()
            .map(|&(title, start, end)| Chapter {
                kind: kind_of(title),
                start: seconds(start),
                end: seconds(end),
            })
            .collect();
        markers(&chapters, seconds(1000))
            .into_iter()
            .map(|marker| (marker.kind, marker.start.as_secs(), marker.end.as_secs()))
            .collect()
    }

    #[test]
    fn knows_every_name_whatever_its_case() {
        for (kind, names) in NAMES {
            for name in names {
                assert_eq!(kind_of(name), Some(kind), "{name}");
                assert_eq!(kind_of(&name.to_uppercase()), Some(kind), "{name}");
                assert_eq!(kind_of(&format!(" 12.  {name} ")), Some(kind), "{name}");
            }
        }
    }

    #[test]
    fn needs_every_part_of_a_title_to_name_the_same_kind() {
        for (title, kind) in [
            (
                "2. Title Sequence & Opening Credits",
                Some(MarkerKind::Intro),
            ),
            ("Outro, Credits and End Titles", Some(MarkerKind::Credits)),
            ("Recap,", Some(MarkerKind::Recap)),
            ("The Recap Room", None),
            ("Recap and Intro", None),
            ("Intro and the Sandcastle", None),
            ("Chapter 1", None),
            ("1", None),
            ("3.", None),
            (" & ", None),
            ("", None),
        ] {
            assert_eq!(kind_of(title), kind, "{title}");
        }
    }

    #[test]
    fn joins_the_chapters_of_a_kind_in_a_row() {
        assert_eq!(
            markers_of(&[
                ("Opening", 10, 20),
                ("Opening Credits", 20, 60),
                ("Scene", 60, 1000),
            ]),
            [(MarkerKind::Intro, 10, 60)],
        );
        assert_eq!(
            markers_of(&[
                ("Opening", 10, 20),
                ("Scene", 20, 30),
                ("Opening Credits", 30, 60),
            ]),
            [(MarkerKind::Intro, 10, 20)],
        );
    }

    #[test]
    fn takes_the_first_intro_and_the_last_credits_of_a_file_of_two_episodes() {
        assert_eq!(
            markers_of(&[
                ("Recap", 0, 10),
                ("Intro", 10, 40),
                ("Credits", 470, 500),
                ("Intro", 510, 540),
                ("Credits", 960, 1000),
            ]),
            [
                (MarkerKind::Intro, 10, 40),
                (MarkerKind::Recap, 0, 10),
                (MarkerKind::Credits, 960, 1000),
            ],
        );
    }

    #[test]
    fn leaves_out_the_chapters_in_an_implausible_place() {
        for chapter in [
            ("Credits", 0, 1000),
            ("Credits", 900, 939),
            ("Intro", 480, 510),
        ] {
            assert_eq!(markers_of(&[chapter]), [], "{chapter:?}");
        }
        assert_eq!(
            markers_of(&[
                ("Credits", 0, 30),
                ("Scene", 30, 950),
                ("Credits", 950, 1000)
            ]),
            [(MarkerKind::Credits, 950, 1000)],
        );
    }

    #[test]
    fn reads_a_title_whatever_the_case_of_its_tag() {
        for key in ["title", "TITLE", "Title"] {
            let probed: ProbedChapter = serde_json::from_value(json!({
                "start_time": "0.000000",
                "end_time": "30.000000",
                "tags": {"language": "eng", key: "Intro"},
            }))
            .unwrap();
            assert_eq!(probed.title(), Some("Intro"), "{key}");
        }
    }

    #[test]
    fn counts_from_the_start_of_a_file_whose_times_start_late() {
        let chapter = |title: &str, start: &str, end: &str| json!({"start_time": start, "end_time": end, "tags": {"title": title}});
        let probe: Probe = serde_json::from_value(json!({
            "format": {"start_time": "1000.000000"},
            "chapters": [
                chapter("Intro", "1010.500000", "1040.000000"),
                chapter("Recap", "999.000000", "1010.500000"),
                chapter("Credits", "0.000000", "1000.000000"),
                {"start_time": "1040.000000", "end_time": "1100.000000"},
            ],
        }))
        .unwrap();

        let chapters = probe.chapters();

        // The one that ends as the file starts is gone, and the one across its start is cut
        assert_eq!(
            chapters,
            [
                Chapter {
                    kind: Some(MarkerKind::Recap),
                    start: Duration::ZERO,
                    end: Duration::from_millis(10_500),
                },
                Chapter {
                    kind: Some(MarkerKind::Intro),
                    start: Duration::from_millis(10_500),
                    end: seconds(40),
                },
                Chapter {
                    kind: None,
                    start: seconds(40),
                    end: seconds(100),
                },
            ],
        );
    }
}
