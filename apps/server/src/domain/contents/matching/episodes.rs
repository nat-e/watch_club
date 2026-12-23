//! Finding the TV Show Episodes a file holds among its TV Show's, which TMDB numbers apart from
//! TVDB: TVDB splits some episodes that TMDB keeps whole.
//!
//! Sonarr, and the file names it writes, number episodes like TVDB. After an episode that TVDB
//! splits in two, such as The Depot's "Flat Tire", the numbers drift apart for the rest of the
//! season: the file numbered S04E02 is "Flat Tire (2)", while TMDB's S04E02 is "Harbor Road
//! Detour". Titles, and the days episodes aired, find them again, as Phoenix does.

use std::sync::LazyLock;

use fancy_regex::Regex;

use super::{EpisodeIdentity, MatchedPart};
use crate::domain::contents::Media;

/// A part number at the end of a title, such as `(2)`, `[Part 2]` or `, Part 2`
static PART_MARKER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\s*(?:[\(\[]\s*(?:part\s*)?(\d+)\s*[\)\]]|[,:\-–]?\s*part\s+(\d+))\s*$")
        .expect("the part marker's pattern is valid")
});

/// The `'s` and apostrophes that some titles write and others leave out
static APOSTROPHES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"['’]s?\b").expect("the apostrophes' pattern is valid"));

/// The runs of anything but letters and digits, such as punctuation
static NOT_WORDS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[^\p{L}\p{N}]+").expect("the separators' pattern is valid"));

/// Returns the Parts of the TV Show's Episodes that the file's episodes are, in watching order, or
/// None when one of them is none of its Episodes.
///
/// Each of the file's episodes is the TV Show Episode:
/// 1. with its season and number, when their titles match;
/// 2. else with its title, that aired within a day of it, or in its season when the file gives no
///    air date, as with a file name;
/// 3. else with its season and number.
///
/// An episode found by its title, whose title ends with a part number while the TV Show Episode's
/// doesn't, is that Part of it: "Flat Tire (2)" is Part 2 of "Flat Tire". Any other is its first
/// Part.
pub(super) fn find_parts(
    tv_show_episodes: &[Media],
    file_episodes: &[EpisodeIdentity],
) -> Option<Vec<MatchedPart>> {
    let mut parts = Vec::with_capacity(file_episodes.len());
    for file_episode in file_episodes {
        let part = find_part(tv_show_episodes, file_episode)?;
        // Two halves of one story that a file holds, such as "Flat Tire (1)" and "(2)" in a file of
        // TMDB's whole "Flat Tire", are each a Part, but the same one only once
        if !parts.contains(&part) {
            parts.push(part);
        }
    }
    Some(parts)
}

/// Returns the Part of the TV Show's Episodes that the file's episode is, or None when it's none of
/// them, such as a special, which TV Shows are saved without.
fn find_part(tv_show_episodes: &[Media], file_episode: &EpisodeIdentity) -> Option<MatchedPart> {
    let numbered = tv_show_episodes.iter().find(|episode| {
        episode.group_number == Some(file_episode.season_number)
            && episode.number_in_group == Some(file_episode.episode_number)
    });
    let file_title = file_episode.title.as_deref().map(Title::parse);

    if let Some(file_title) = &file_title {
        // A part number here ends a story told over two differently titled episodes, so it's the
        // first Part of the one with its number
        if let Some(episode) = numbered
            && file_title.names(episode)
        {
            return Some(first_part(episode));
        }

        let titled = tv_show_episodes
            .iter()
            .find(|episode| file_title.names(episode) && aired_close(file_episode, episode));
        if let Some(episode) = titled {
            return Some(MatchedPart {
                media_id: episode.id,
                number: file_title.part_number_in(episode),
                name: None,
            });
        }
    }

    numbered.map(first_part)
}

/// Returns the first Part of the TV Show Episode.
fn first_part(episode: &Media) -> MatchedPart {
    MatchedPart {
        media_id: episode.id,
        number: 1,
        name: None,
    }
}

/// Returns whether the file's episode aired within a day of the TV Show Episode, or, when the file
/// gives no air date, whether they're in the same season.
fn aired_close(file_episode: &EpisodeIdentity, episode: &Media) -> bool {
    match (file_episode.air_date, episode.release_date) {
        (Some(file_aired), Some(aired)) => {
            let days_apart = file_aired
                .since(aired)
                .map_or(i32::MAX, |span| span.get_days());
            days_apart.abs() <= 1
        }
        (None, _) => episode.group_number == Some(file_episode.season_number),
        (Some(_), None) => false,
    }
}

/// A title as matching compares it, without what titles write differently, and the part number it
/// ends with, if any.
#[derive(Debug, PartialEq, Eq)]
struct Title {
    /// In lowercase, without its part number, punctuation, `'s` or leading article, such as
    /// `flat tire` for "The Flat Tire (2)"
    key: String,
    part_number: Option<i32>,
}

impl Title {
    /// Reads the title, such as "Flat Tire (2)".
    fn parse(title: &str) -> Self {
        let part_number = PART_MARKER
            .captures(title)
            .ok()
            .flatten()
            .and_then(|captures| captures.get(1).or_else(|| captures.get(2)))
            .and_then(|number| number.as_str().parse().ok());

        let without_part = PART_MARKER.replace(title, "");
        let lowercase = without_part.to_lowercase().replace('&', "and");
        let without_apostrophes = APOSTROPHES.replace_all(&lowercase, "");
        let words = NOT_WORDS.replace_all(&without_apostrophes, " ");
        let words = words.trim();
        let key = ["the ", "a ", "an "]
            .iter()
            .find_map(|article| words.strip_prefix(article))
            .unwrap_or(words)
            .to_owned();

        Self { key, part_number }
    }

    /// Returns whether this title, a file's, names the TV Show Episode: theirs are the same, and
    /// so are their part numbers when the TV Show Episode's has one.
    fn names(&self, episode: &Media) -> bool {
        let Some(title) = episode.title.as_deref().map(Self::parse) else {
            return false;
        };
        self.key == title.key
            && (title.part_number.is_none() || title.part_number == self.part_number)
    }

    /// Returns the number of the Part of the TV Show Episode that this title, a file's, names: its
    /// part number when the TV Show Episode's title has none, as when TMDB keeps whole what TVDB
    /// splits, else 1.
    fn part_number_in(&self, episode: &Media) -> i32 {
        let episode_part_number = episode
            .title
            .as_deref()
            .and_then(|title| Self::parse(title).part_number);
        match (self.part_number, episode_part_number) {
            (Some(number), None) => number,
            _ => 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use uuid::Uuid;

    use super::*;
    use crate::domain::contents::MediaId;

    /// Returns a TV Show Episode of season 4, aired on that day of October 2009.
    fn episode(number: i32, title: &str, day: i8) -> Media {
        Media {
            id: MediaId(Uuid::from_u128(u128::try_from(number).unwrap())),
            group_number: Some(4),
            number_in_group: Some(number),
            title: Some(title.to_owned()),
            overview: None,
            image: None,
            release_date: Some(date(2009, 10, day)),
            runtime_seconds: None,
            is_in_library: false,
        }
    }

    /// The Depot's season 4 at TMDB, which keeps whole the episodes TVDB splits in two
    fn the_depot_season_4() -> Vec<Media> {
        vec![
            episode(1, "Flat Tire", 1),
            episode(2, "Harbor Road Detour", 8),
            episode(3, "Opening Day", 15),
        ]
    }

    /// Returns an episode of season 4 that a file holds, as Sonarr names it.
    fn file_episode(number: i32, title: &str, aired_on: Option<i8>) -> EpisodeIdentity {
        EpisodeIdentity {
            season_number: 4,
            episode_number: number,
            title: Some(title.to_owned()),
            air_date: aired_on.map(|day| date(2009, 10, day)),
        }
    }

    /// Returns the Part with this number of the TV Show Episode with this number.
    fn part(episode_number: i32, number: i32) -> MatchedPart {
        MatchedPart {
            media_id: MediaId(Uuid::from_u128(u128::try_from(episode_number).unwrap())),
            number,
            name: None,
        }
    }

    #[test]
    fn finds_the_episode_with_the_same_number_and_title() {
        let parts = find_parts(
            &the_depot_season_4(),
            &[file_episode(1, "Flat Tire (1)", Some(1))],
        );

        assert_eq!(parts, Some(vec![part(1, 1)]));
    }

    #[test]
    fn finds_by_title_and_air_date_the_episodes_whose_numbers_drifted() {
        let parts = find_parts(
            &the_depot_season_4(),
            &[file_episode(2, "Flat Tire (2)", Some(1))],
        );
        assert_eq!(parts, Some(vec![part(1, 2)]));

        let parts = find_parts(
            &the_depot_season_4(),
            &[file_episode(3, "Harbor Road Detour (1)", Some(8))],
        );
        assert_eq!(parts, Some(vec![part(2, 1)]));
    }

    #[test]
    fn finds_by_title_in_the_same_season_when_the_file_gives_no_air_date() {
        let parts = find_parts(
            &the_depot_season_4(),
            &[file_episode(5, "Opening Day (1)", None)],
        );

        assert_eq!(parts, Some(vec![part(3, 1)]));
    }

    #[test]
    fn doesnt_take_a_same_titled_episode_that_aired_on_another_day() {
        let parts = find_parts(
            &the_depot_season_4(),
            &[file_episode(3, "Flat Tire", Some(20))],
        );

        // The same number, as no title matched
        assert_eq!(parts, Some(vec![part(3, 1)]));
    }

    #[test]
    fn compares_titles_without_case_punctuation_articles_or_apostrophes() {
        let episodes = vec![episode(1, "The Gardener's End & More", 27)];

        let parts = find_parts(
            &episodes,
            &[file_episode(9, "gardener end and more!", None)],
        );

        assert_eq!(parts, Some(vec![part(1, 1)]));
    }

    #[test]
    fn keeps_the_number_of_a_title_that_tmdb_also_numbers() {
        let episodes = vec![
            episode(1, "The Errand (1)", 27),
            episode(2, "The Errand (2)", 27),
        ];

        let parts = find_parts(&episodes, &[file_episode(7, "The Errand (2)", Some(27))]);

        assert_eq!(parts, Some(vec![part(2, 1)]));
    }

    #[test]
    fn falls_back_to_the_number_when_no_title_matches() {
        let parts = find_parts(
            &the_depot_season_4(),
            &[file_episode(2, "Un titre traduit", Some(8))],
        );

        assert_eq!(parts, Some(vec![part(2, 1)]));
    }

    #[test]
    fn holds_a_part_of_each_episode_of_a_file_and_each_part_once() {
        let parts = find_parts(
            &the_depot_season_4(),
            &[
                file_episode(1, "Flat Tire (1)", Some(1)),
                file_episode(2, "Flat Tire (2)", Some(1)),
                file_episode(3, "Harbor Road Detour (1)", Some(8)),
                file_episode(4, "Harbor Road Detour (2)", Some(8)),
            ],
        );

        assert_eq!(
            parts,
            Some(vec![part(1, 1), part(1, 2), part(2, 1), part(2, 2)])
        );
    }

    #[test]
    fn is_none_when_one_episode_of_the_file_is_none_of_the_tv_shows() {
        let parts = find_parts(
            &the_depot_season_4(),
            &[
                file_episode(3, "Opening Day", Some(15)),
                file_episode(15, "Late Shift", Some(30)),
            ],
        );

        assert_eq!(parts, None);
    }

    #[test]
    fn reads_the_part_number_of_each_way_titles_write_it() {
        for title in [
            "Flat Tire (2)",
            "Flat Tire [Part 2]",
            "Flat Tire, Part 2",
            "Flat Tire - Part 2",
        ] {
            assert_eq!(
                Title::parse(title),
                Title {
                    key: "flat tire".to_owned(),
                    part_number: Some(2),
                },
                "{title}"
            );
        }
    }
}
