//! What the title of a track says of it, such as "French VFQ", "Director's Commentary" or "English
//! SDH": its language and region, and whether it's a commentary, an audio description, forced or
//! SDH. Files often tag their tracks wrongly, or not at all, and their titles tell more.

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use super::languages::{canonical_tag, language_of};

/// The region or script each word names. A European word leaves it to the language: European
/// Spanish is Spain's, but European French is France's
const REGIONS: &[(&str, &str)] = &[
    ("canada", "CA"),
    ("canadian", "CA"),
    ("canadien", "CA"),
    ("canadienne", "CA"),
    ("quebec", "CA"),
    ("quebecois", "CA"),
    ("quebecoise", "CA"),
    ("vfq", "CA"),
    ("france", "FR"),
    ("parisian", "FR"),
    ("parisien", "FR"),
    ("vff", "FR"),
    ("spain", "ES"),
    ("espana", "ES"),
    ("espagne", "ES"),
    ("castilian", "ES"),
    ("castellano", "ES"),
    ("castillan", "ES"),
    ("latin", "419"),
    ("latine", "419"),
    ("latino", "419"),
    ("latinoamerica", "419"),
    ("latinoamericano", "419"),
    ("latam", "419"),
    ("brazil", "BR"),
    ("brazilian", "BR"),
    ("brasil", "BR"),
    ("brasileiro", "BR"),
    ("bresil", "BR"),
    ("bresilien", "BR"),
    ("portugal", "PT"),
    ("simplified", "Hans"),
    ("simplifie", "Hans"),
    ("traditional", "Hant"),
    ("traditionnel", "Hant"),
];

/// The words of `REGIONS` that say more than a region: which country dubbed the audio
const DUB_WORDS: &[&str] = &["vfq", "vff"];

/// The words that leave the region to the language, and the region each language then has
const EUROPEAN_WORDS: &[&str] = &["european", "europeen", "europeenne", "europe"];
const EUROPEAN_REGIONS: &[(&str, &str)] = &[("es", "ES"), ("pt", "PT"), ("fr", "FR")];

/// The words of titles that say a Text Track is forced, or full, which wins
const FORCED_WORDS: &[&str] = &["forced", "foreign", "force", "forces", "signs"];
const FULL_WORDS: &[&str] = &["full", "complet", "complete", "completo"];

/// The words of titles that say a Text Track is SDH, though `sme` is also Northern Sami's code.
/// `hi`, hearing impaired, says so too, unless it's Hindi's code
const SDH_WORDS: &[&str] = &[
    "sdh",
    "shd",
    "cc",
    "sme",
    "hearing",
    "deaf",
    "malentendants",
];

const COMMENTARY_WORDS: &[&str] = &[
    "commentary",
    "commentaries",
    "commentaire",
    "commentaires",
    "komentarz",
    "komentarze",
];
const AUDIO_DESCRIPTION_WORDS: &[&str] = &[
    "ad",
    "audiodescription",
    "audiodeskrypcja",
    "description",
    "descriptive",
    "described",
];

/// A release's name, such as `Signs.of.Thaw.2005.1080p.BluRay.x264-GROUP`, has one of these words
/// among many others, unlike a title such as "English - 1080p"
const RELEASE_WORDS: &[&str] = &[
    "hevc", "bluray", "webrip", "webdl", "hdtv", "dvdrip", "brrip",
];
const RELEASE_NAME_MIN_WORDS: usize = 5;

/// The names of languages, in English and in each language itself, such as "french", "francais",
/// "deutsch" or "norwegian bokmal", in lowercase and without accents, by their two-letter code. A
/// name of several words also counts by its last one, such as "greek" for ISO's "Modern Greek",
/// unless that's another language's name. Words that name a region too, such as "latin", count as
/// regions
static LANGUAGE_NAMES: LazyLock<HashMap<String, &'static str>> = LazyLock::new(|| {
    let names: Vec<(Vec<String>, &'static str)> = isolang::languages()
        .filter_map(|language| Some((language, language.to_639_1()?)))
        .flat_map(|(language, code)| {
            [Some(language.to_name()), language.to_autonym()]
                .into_iter()
                .flatten()
                .map(move |name| (words_of(name), code))
        })
        .filter(|(words, _)| !words.is_empty())
        .collect();

    let mut by_name = HashMap::new();
    for (words, code) in &names {
        let name = words.join(" ");
        if region_of(&name).is_none() {
            by_name.entry(name).or_insert(*code);
        }
    }
    for (words, code) in &names {
        if let [_, .., last] = words.as_slice()
            && region_of(last).is_none()
        {
            by_name.entry(last.clone()).or_insert(*code);
        }
    }
    by_name
});

/// The most words a language's name has, such as "norwegian bokmal"
const LANGUAGE_NAME_MAX_WORDS: usize = 3;

/// The words of a track's title, in lowercase and without accents. A title that is a release's
/// name has none: its words say nothing about the track.
#[derive(Debug, Default)]
pub(in crate::domain) struct Title {
    /// Its words, with the hyphens of tags such as `pt-BR`
    tokens: Vec<String>,
    /// Its words, split at hyphens too
    words: Vec<String>,
}

impl Title {
    /// Reads the title's words, none for a track without a title.
    pub(in crate::domain) fn parse(title: Option<&str>) -> Self {
        let Some(title) = title else {
            return Self::default();
        };
        let tokens: Vec<String> = fold(title)
            .split(|c: char| !c.is_alphanumeric() && c != '-')
            .filter(|token| !token.is_empty())
            .map(str::to_owned)
            .collect();
        let words: Vec<String> = tokens
            .iter()
            .flat_map(|token| token.split('-'))
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect();

        let is_release_name =
            words.len() >= RELEASE_NAME_MIN_WORDS && words.iter().any(|word| is_release_word(word));
        if is_release_name {
            return Self::default();
        }
        Self { tokens, words }
    }

    /// Returns the language of a track with this title and the language tag its file gives it:
    /// the tag, else the language the title names, else a code in the title. With the region or
    /// script the tag has, else a code of the same language in the title, such as `pt-BR`, else a
    /// word of the title, such as "VFQ".
    pub(super) fn language(&self, tag: Option<&str>) -> Option<String> {
        let title_code = self.language_code();
        let tag = tag
            .and_then(canonical_tag)
            .or_else(|| self.language_named().map(str::to_owned))
            .or_else(|| title_code.clone())?;
        let language = language_of(&tag);

        // The tag already has a region or script
        if tag != language {
            return Some(tag);
        }
        if let Some(title_code) = title_code
            && title_code != language
            && language_of(&title_code) == language
        {
            return Some(title_code);
        }
        let region = self
            .words
            .iter()
            .find_map(|word| region_in_language(word, language));
        match region {
            Some(region) => canonical_tag(&format!("{language}-{region}")).or(Some(tag)),
            None => Some(tag),
        }
    }

    /// Returns the two-letter code of the language the title names, such as `nb` for "Norwegian
    /// Bokmål", trying the names of several words first.
    fn language_named(&self) -> Option<&'static str> {
        (1..=LANGUAGE_NAME_MAX_WORDS).rev().find_map(|size| {
            self.words
                .windows(size)
                .find_map(|words| LANGUAGE_NAMES.get(&words.join(" ")).copied())
        })
    }

    /// Returns whether the title says the track is a commentary.
    pub(in crate::domain) fn says_commentary(&self) -> bool {
        self.has_word(COMMENTARY_WORDS)
    }

    /// Returns whether the title says the track is an audio description, for blind and partially
    /// sighted viewers.
    pub(in crate::domain) fn says_audio_description(&self) -> bool {
        self.has_word(AUDIO_DESCRIPTION_WORDS)
    }

    /// Returns whether the title says the track is forced, or full, which wins, or None when it
    /// says neither.
    pub(super) fn says_forced(&self) -> Option<bool> {
        if self.has_word(FULL_WORDS) {
            Some(false)
        } else if self.has_word(FORCED_WORDS) {
            Some(true)
        } else {
            None
        }
    }

    /// Returns whether the title says the track is an SDH Text Track, which `hi` says unless the
    /// track is in Hindi.
    pub(super) fn says_sdh(&self, language: Option<&str>) -> bool {
        let is_hindi = language.is_some_and(|tag| language_of(tag) == "hi");
        self.has_word(SDH_WORDS) || (!is_hindi && self.has_word(&["hi"]))
    }

    /// Returns the language of a code in the title, such as `en` or `pt-br`, nearest the end first.
    /// A title's other words are often codes too, such as `srt` or `sme`, so only languages with a
    /// two-letter code count, the words of track kinds don't, and `hi` names Hindi only without
    /// another language.
    fn language_code(&self) -> Option<String> {
        let mut tokens: Vec<&str> = self
            .tokens
            .iter()
            .rev()
            .map(String::as_str)
            .filter(|token| !is_track_kind_word(token))
            .collect();
        tokens.sort_by_key(|token| *token == "hi");

        tokens
            .into_iter()
            .find_map(|token| canonical_tag(token).filter(|tag| language_of(tag).len() == 2))
    }

    /// Returns whether the title has one of the words.
    fn has_word(&self, words: &[&str]) -> bool {
        self.words.iter().any(|word| words.contains(&word.as_str()))
    }
}

/// Returns what a track's title adds to the names of its language: the title without the words it
/// starts with that only repeat them, or None when nothing is left. In French from Canada, "Français
/// VFQ" adds "VFQ", and "French (Canadien)" adds nothing.
///
/// `known_names` are the names to leave out, such as "French (Canada)" and "Canadian French". It
/// leaves out the language's codes too, and the words that name its region.
pub(in crate::domain) fn title_addition(
    title: &str,
    language_tag: Option<&str>,
    known_names: &[String],
) -> Option<String> {
    let known_words: HashSet<String> = known_names.iter().flat_map(|name| words_of(name)).collect();
    let is_known = |word: &str| {
        known_words.contains(word) || language_tag.is_some_and(|tag| repeats_tag(word, tag))
    };

    // An accent apart from its letter would split the word
    let title: String = title.nfc().collect();
    let mut rest = title.as_str();
    loop {
        rest = rest.trim_start_matches(|c: char| !c.is_alphanumeric());
        let word_length = rest
            .find(|c: char| !c.is_alphanumeric())
            .unwrap_or(rest.len());
        let (word, after) = rest.split_at(word_length);
        if word.is_empty() {
            return None;
        }
        if !is_known(&fold(word)) {
            break;
        }
        rest = after;
    }

    Some(without_unopened_brackets(rest).trim_end().to_owned())
}

/// Returns whether the word of a title only repeats the tag: a code of its language, such as `fre`
/// for `fr-CA`, or its script or region, such as `ca` or "canadien".
fn repeats_tag(word: &str, tag: &str) -> bool {
    let language = language_of(tag);
    let is_in_tag = |subtag: &str| tag.split('-').any(|each| each.eq_ignore_ascii_case(subtag));

    let names_region =
        !DUB_WORDS.contains(&word) && region_in_language(word, language).is_some_and(is_in_tag);
    is_in_tag(word) || names_region || canonical_tag(word).as_deref() == Some(language)
}

/// Returns the text without the closing brackets that it doesn't open: "VFQ) 5.1" → "VFQ 5.1".
fn without_unopened_brackets(text: &str) -> String {
    let mut open_count = 0;
    text.chars()
        .filter(|c| match c {
            '(' | '[' => {
                open_count += 1;
                true
            }
            ')' | ']' if open_count == 0 => false,
            ')' | ']' => {
                open_count -= 1;
                true
            }
            _ => true,
        })
        .collect()
}

/// Returns the text in lowercase, without accents: "Québécois" → "quebecois".
fn fold(text: &str) -> String {
    text.to_lowercase()
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .collect()
}

/// Returns whether the word says a Text Track's kind, such as `forced` or `sdh`, rather than its
/// language.
fn is_track_kind_word(word: &str) -> bool {
    [FORCED_WORDS, FULL_WORDS, SDH_WORDS]
        .iter()
        .any(|words| words.contains(&word))
}

/// Returns the region or script the word names for this language, such as `PT` for "european" in
/// Portuguese.
fn region_in_language(word: &str, language: &str) -> Option<&'static str> {
    if EUROPEAN_WORDS.contains(&word) {
        find(EUROPEAN_REGIONS, language)
    } else {
        region_of(word)
    }
}

/// Returns the region or script the word names, such as `CA` for "vfq".
fn region_of(word: &str) -> Option<&'static str> {
    find(REGIONS, word)
}

/// Returns the words of a name, in lowercase and without accents: "Norwegian Bokmål" → `norwegian`,
/// `bokmal`.
fn words_of(name: &str) -> Vec<String> {
    fold(name)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Returns whether the word is one that only a release's name has, such as `1080p` or `x264`.
fn is_release_word(word: &str) -> bool {
    let is_resolution = word.strip_suffix('p').is_some_and(|digits| {
        (3..=4).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit())
    });
    let is_codec = matches!(word, "x264" | "x265" | "h264" | "h265");
    is_resolution || is_codec || RELEASE_WORDS.contains(&word)
}

/// Returns the value of the key in a list of pairs.
fn find(pairs: &[(&str, &'static str)], key: &str) -> Option<&'static str> {
    pairs
        .iter()
        .find(|(candidate, _)| *candidate == key)
        .map(|(_, value)| *value)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the language of a track with this tag and title.
    fn language(tag: Option<&str>, title: &str) -> Option<String> {
        Title::parse(Some(title)).language(tag)
    }

    #[test]
    fn takes_the_language_of_the_tag_first() {
        assert_eq!(language(Some("fre"), "English").as_deref(), Some("fr"));
        assert_eq!(language(Some("eng"), "").as_deref(), Some("en"));
    }

    #[test]
    fn takes_the_language_the_title_names_without_a_tag() {
        assert_eq!(language(None, "French").as_deref(), Some("fr"));
        assert_eq!(language(None, "Français").as_deref(), Some("fr"));
        assert_eq!(language(None, "Deutsch").as_deref(), Some("de"));
        assert_eq!(language(None, "Polski").as_deref(), Some("pl"));
        assert_eq!(language(Some("und"), "Spanish").as_deref(), Some("es"));
        assert_eq!(language(None, "Greek").as_deref(), Some("el"));
        assert_eq!(language(None, "Norwegian Bokmål").as_deref(), Some("nb"));
        assert_eq!(language(None, "Norwegian").as_deref(), Some("no"));
    }

    #[test]
    fn takes_a_code_in_the_title_last() {
        assert_eq!(language(None, "Track pt-BR").as_deref(), Some("pt-BR"));
        assert_eq!(language(None, "Audio en").as_deref(), Some("en"));
        assert_eq!(language(None, "Track 2"), None);
    }

    #[test]
    fn takes_the_region_from_the_tag_then_a_code_then_a_word() {
        assert_eq!(
            language(Some("fr-CA"), "French VFF").as_deref(),
            Some("fr-CA")
        );
        assert_eq!(
            language(Some("por"), "Portuguese pt-BR").as_deref(),
            Some("pt-BR")
        );
        assert_eq!(
            language(Some("fre"), "Français VFQ").as_deref(),
            Some("fr-CA")
        );
        assert_eq!(
            language(Some("spa"), "Spanish Latin American").as_deref(),
            Some("es-419")
        );
        assert_eq!(
            language(Some("chi"), "Chinese Simplified").as_deref(),
            Some("zh-Hans")
        );
        assert_eq!(
            language(Some("spa"), "European Spanish").as_deref(),
            Some("es-ES")
        );
        assert_eq!(language(Some("fre"), "French").as_deref(), Some("fr"));
    }

    #[test]
    fn ignores_a_title_that_is_a_release_name() {
        let title = Title::parse(Some("Signs.of.Thaw.2005.1080p.BluRay.x264-GROUP"));

        assert_eq!(title.language(None), None);
        assert!(!title.says_commentary());
    }

    #[test]
    fn keeps_a_short_title_with_a_release_word() {
        assert_eq!(language(None, "English - 1080p").as_deref(), Some("en"));
    }

    #[test]
    fn says_whether_the_track_is_forced_or_full_which_wins() {
        let says_forced = |title: &str| Title::parse(Some(title)).says_forced();

        assert_eq!(says_forced("English Forced"), Some(true));
        assert_eq!(says_forced("Signs & Songs"), Some(true));
        assert_eq!(says_forced("fr.forced"), Some(true));
        assert_eq!(says_forced("French Full"), Some(false));
        assert_eq!(says_forced("Français (Complet)"), Some(false));
        assert_eq!(says_forced("Full Forced"), Some(false));
        assert_eq!(says_forced("English"), None);
        assert_eq!(
            says_forced("Signs.of.Thaw.2005.1080p.BluRay.x264-GROUP"),
            None
        );
    }

    #[test]
    fn says_whether_the_track_is_sdh_unless_hi_is_hindi() {
        let says_sdh =
            |title: &str, language: Option<&str>| Title::parse(Some(title)).says_sdh(language);

        assert!(says_sdh("English SDH", Some("en")));
        assert!(says_sdh("English (CC)", Some("en")));
        assert!(says_sdh("Français malentendants", Some("fr")));
        assert!(says_sdh("en.hi", Some("en")));
        assert!(!says_sdh("hi", Some("hi")));
        assert!(says_sdh("Hindi SDH", Some("hi")));
        assert!(!says_sdh("English", Some("en")));
    }

    #[test]
    fn takes_no_language_from_the_words_of_track_kinds() {
        assert_eq!(language(None, "sme"), None);
        assert_eq!(language(None, "en.sdh").as_deref(), Some("en"));
        assert_eq!(language(None, "en.hi").as_deref(), Some("en"));
        assert_eq!(language(None, "hi").as_deref(), Some("hi"));
        assert_eq!(language(None, "pt-BR.forced").as_deref(), Some("pt-BR"));
    }

    #[test]
    fn says_whether_the_track_is_a_commentary_or_an_audio_description() {
        assert!(Title::parse(Some("Director's Commentary")).says_commentary());
        assert!(Title::parse(Some("Commentaire du réalisateur")).says_commentary());
        assert!(Title::parse(Some("English (Audio Description)")).says_audio_description());
        assert!(Title::parse(Some("Français AD")).says_audio_description());
        assert!(!Title::parse(Some("English 5.1")).says_commentary());
        assert!(!Title::parse(None).says_audio_description());
    }
}
