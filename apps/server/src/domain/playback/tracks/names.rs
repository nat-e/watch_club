//! What the Player calls each track in the User's Locale: its language, then in one pair of
//! parentheses its script and region, and what sets it apart from the others in that language, such
//! as "French (Canada, VFQ)" or "English (SDH)". Original audio also says so: "English - Original".

use std::{cmp::Reverse, collections::HashSet};

use icu_locale::{
    LanguageIdentifier,
    names::{
        DisplayNamesPreferences, LanguageDisplay, LanguageIdentifierDisplayName,
        LanguageIdentifierDisplayNameOptions, RegionDisplayName, ScriptDisplayName,
    },
    subtags::Language,
};
use unicode_normalization::char::is_combining_mark;
use writeable::TryWriteable;

use crate::domain::{
    accounts::preferences::Locale,
    library::tracks::{
        AudioTrack, TextTrack, Title, canonical_tag, fold, language_of, region_words,
        same_language, spoken_language_of,
    },
};

/// Returns the name of each Audio Track in the Locale, in their order, no two alike.
///
/// A track without a language is named after the Content's original language, which it counts as
/// being in.
pub(super) fn audio_track_names<'a>(
    tracks: impl IntoIterator<Item = &'a AudioTrack>,
    original_language: Option<&str>,
    locale: Locale,
) -> Vec<String> {
    let names = tracks
        .into_iter()
        .map(|track| audio_track_name(track, original_language, locale));
    number_repeated_names(names)
}

/// Returns the name of each Text Track in the Locale, in their order, no two alike.
pub(super) fn text_track_names<'a>(
    tracks: impl IntoIterator<Item = &'a TextTrack>,
    locale: Locale,
) -> Vec<String> {
    let names = tracks
        .into_iter()
        .map(|track| text_track_name(track, locale));
    number_repeated_names(names)
}

/// The name of a track, which others of its file can share.
struct TrackName {
    /// Such as "French"
    language: String,
    /// What the parentheses hold, such as "Canada" and "VFQ"
    qualifiers: Vec<String>,
    /// What it ends with after its number, such as "Original"
    ending: Option<&'static str>,
}

impl TrackName {
    /// Writes the name, with a number for all but the first track that has it, such as "English 2 -
    /// Original".
    fn write(&self, number: usize) -> String {
        let mut parts = vec![self.language.clone()];
        if !self.qualifiers.is_empty() {
            // As CLDR writes parentheses within others
            let qualifiers = self.qualifiers.join(", ");
            let qualifiers = qualifiers.replace('(', "[").replace(')', "]");
            parts.push(format!("({qualifiers})"));
        }
        if number > 1 {
            parts.push(number.to_string());
        }
        if let Some(ending) = self.ending {
            parts.push(format!("- {ending}"));
        }

        parts.join(" ")
    }
}

/// Writes the names, numbering those that would be alike, such as "English" then "English 2". HLS
/// asks for names of their own, and Google's player on TVs merges the tracks that share one.
fn number_repeated_names(names: impl IntoIterator<Item = TrackName>) -> Vec<String> {
    let mut names_taken: HashSet<String> = HashSet::new();
    names
        .into_iter()
        .map(|name| {
            let mut number = 1;
            let mut written = name.write(number);
            while !names_taken.insert(written.clone()) {
                number += 1;
                written = name.write(number);
            }
            written
        })
        .collect()
}

/// Returns the name of the Audio Track: its language, whether it's a commentary or an audio
/// description, and what its title adds to that. A commentary or an audio description is never
/// marked as original: that's the film's own sound.
fn audio_track_name(
    track: &AudioTrack,
    original_language: Option<&str>,
    locale: Locale,
) -> TrackName {
    let language = track.language.as_deref().or(original_language);
    let is_original = !track.is_commentary
        && !track.is_audio_description
        && language
            .zip(original_language)
            .is_some_and(|(language, original)| same_language(language, original));

    let mut name = named_after_language(language, locale);

    // The title of a commentary often says so in its own words, such as "Director's Commentary"
    let title = Title::parse(track.title.as_deref());
    if track.is_commentary && !title.says_commentary() {
        name.qualifiers.push(commentary_name(locale).to_owned());
    }
    if track.is_audio_description && !title.says_audio_description() {
        name.qualifiers
            .push(audio_description_name(locale).to_owned());
    }

    if let Some(title) = &track.title {
        name.qualifiers
            .extend(title_addition(title, language, is_original));
    }

    name.ending = is_original.then(|| original_name(locale));
    name
}

/// Returns the name of the Text Track: its language, and whether it's forced or SDH.
fn text_track_name(track: &TextTrack, locale: Locale) -> TrackName {
    let mut name = named_after_language(track.language.as_deref(), locale);
    if track.is_forced {
        name.qualifiers.push(forced_name(locale).to_owned());
    } else if track.is_sdh {
        name.qualifiers.push(sdh_name(locale).to_owned());
    }
    name
}

/// Returns what the Player calls an Audio Track in the Content's original language.
const fn original_name(locale: Locale) -> &'static str {
    match locale {
        Locale::EnUs | Locale::FrFr => "Original",
        Locale::PlPl => "Oryginalny",
    }
}

/// Returns what the Player calls a commentary whose title doesn't say it's one.
const fn commentary_name(locale: Locale) -> &'static str {
    match locale {
        Locale::EnUs => "Commentary",
        Locale::FrFr => "Commentaire",
        Locale::PlPl => "Komentarz",
    }
}

/// Returns what the Player calls an audio description whose title doesn't say it's one.
const fn audio_description_name(locale: Locale) -> &'static str {
    match locale {
        Locale::EnUs => "Audio description",
        Locale::FrFr => "Audiodescription",
        Locale::PlPl => "Audiodeskrypcja",
    }
}

/// Returns what the Player calls a Forced Text Track, which only translates what the audio's
/// language doesn't cover.
const fn forced_name(locale: Locale) -> &'static str {
    match locale {
        Locale::EnUs => "forced",
        Locale::FrFr => "forcés",
        Locale::PlPl => "wymuszone",
    }
}

/// Returns what the Player calls an SDH Text Track, which also describes sounds for deaf and hard of
/// hearing viewers.
const fn sdh_name(locale: Locale) -> &'static str {
    match locale {
        Locale::EnUs => "SDH",
        Locale::FrFr => "SME",
        Locale::PlPl => "dla niesłyszących",
    }
}

/// Returns the name of a track that only its language tells, with its script and region, such as
/// "Portuguese" with "Brazil", or only CLDR's name for an unknown language without one.
fn named_after_language(tag: Option<&str>, locale: Locale) -> TrackName {
    let id = tag.map_or(LanguageIdentifier::UNKNOWN, language_id);
    let preferences = DisplayNamesPreferences::from(&language_id(locale.language_tag()));
    let standard_name = |id| cldr_name(id, preferences, LanguageDisplay::Standard);
    let full_name =
        standard_name(LanguageIdentifier::from(id.language)).or_else(|| iso_name(id.language));
    let Some(full_name) = full_name else {
        return TrackName {
            language: standard_name(LanguageIdentifier::UNKNOWN).unwrap_or_default(),
            qualifiers: Vec::new(),
            ending: None,
        };
    };

    // Polish has parentheses in some languages' names, such as "norweski (bokmål)"
    let (name, language_qualifier) = full_name
        .strip_suffix(')')
        .and_then(|name| name.split_once(" ("))
        .map_or((full_name.as_str(), None), |(name, qualifier)| {
            (name, Some(qualifier.to_owned()))
        });
    let script = id
        .script
        .map(|script| ScriptDisplayName::new_heavy_with_fallback(preferences, script).to_string());
    let region = id
        .region
        .map(|region| RegionDisplayName::new_light_with_fallback(preferences, region).to_string());

    TrackName {
        // French and Polish name a language in lower case, where the Player shows it on its own
        language: capitalized(name),
        qualifiers: [language_qualifier, script, region]
            .into_iter()
            .flatten()
            .collect(),
        ending: None,
    }
}

/// Returns what an Audio Track's title adds to its name: the title without the names it starts with
/// that only repeat the track's language, script or region, or None when nothing is left. In French
/// from Canada, "Français VFQ" adds "VFQ", and "French (Canadien)" adds nothing.
///
/// It only takes out whole names, from the start: a repeated word is better than a damaged title.
fn title_addition(title: &str, language: Option<&str>, is_original: bool) -> Option<String> {
    // HLS can't write quotes and line breaks
    let title = title.replace('"', "");
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");

    let mut known_names = language.map(names_of_language).unwrap_or_default();
    if is_original {
        known_names.extend(Locale::ALL.map(|locale| folded_words(original_name(locale))));
    }
    // "Latin American" before "Latin", which would leave "American"
    known_names.sort_by_key(|name| Reverse(name.len()));

    let words = words_in(&title);
    let mut rest = words.as_slice();
    while !rest.is_empty() {
        let repeated_count = known_names
            .iter()
            .find(|name| starts_with_name(rest, name))
            .map(Vec::len)
            .or_else(|| language.and_then(|tag| count_words_of_code(&title, rest, tag)));
        let Some(repeated_count) = repeated_count else {
            break;
        };
        rest = &rest[repeated_count..];
    }

    let addition = without_unopened_brackets(&title[rest.first()?.start..]);
    Some(addition.trim_end().to_owned())
}

/// Returns the names that a file's title can give this language, its script and its region, as their
/// words: in every Locale, and in the language itself. For `fr-CA`, these are "French", "Canada",
/// "Canadian French", "Canadian", "français canadien" and others.
fn names_of_language(tag: &str) -> Vec<Vec<String>> {
    let id = language_id(tag);
    let language = LanguageIdentifier::from(id.language);
    // "Norwegian" also names Bokmål
    let spoken_language = language_id(spoken_language_of(tag));
    // The language's own names depend on its script and region, as 繁體中文 does
    let locales = Locale::ALL
        .map(|locale| language_id(locale.language_tag()))
        .into_iter()
        .chain([id.clone(), language.clone()]);

    let mut names: Vec<Vec<String>> = Vec::new();
    for locale in locales {
        let preferences = DisplayNamesPreferences::from(&locale);
        let name_of = |id: &LanguageIdentifier, language_display| {
            cldr_name(id.clone(), preferences, language_display).unwrap_or_default()
        };

        names.extend(names_within(&name_of(
            &spoken_language,
            LanguageDisplay::Standard,
        )));
        names.extend(names_within(&name_of(&id, LanguageDisplay::Standard)));

        // "Canadian French", and "Canadian" alone
        let dialect = name_of(&id, LanguageDisplay::Dialect);
        let language_name = folded_words(&name_of(&language, LanguageDisplay::Standard));
        for name in names_within(&dialect) {
            let region = name
                .strip_suffix(language_name.as_slice())
                .or_else(|| name.strip_prefix(language_name.as_slice()));
            names.extend(region.map(<[String]>::to_vec));
            names.push(name);
        }

        // Such as "UK"
        if let Some(region) = id.region {
            let short_name = RegionDisplayName::new_short_light_with_fallback(preferences, region);
            names.extend(names_within(&short_name.to_string()));
        }
    }
    names.extend(
        iso_name(id.language)
            .iter()
            .flat_map(|name| names_within(name)),
    );
    names.extend(region_words(tag).into_iter().map(folded_words));

    // Single letters, as in "É.-U." for the United States, could be anything in a title
    names.retain(|name| name.iter().any(|word| word.chars().count() > 1));
    names
}

/// Returns the names that one of CLDR's holds, as their words: "French (Canada)" → `french`,
/// `canada`.
fn names_within(name: &str) -> Vec<Vec<String>> {
    // Chinese and Japanese have their own parentheses and commas
    name.split(['(', ')', '[', ']', ',', '（', '）', '，', '、', '،'])
        .map(folded_words)
        .collect()
}

/// A word of a title.
struct Word {
    /// In lowercase, without accents and apostrophes
    folded: String,
    /// Where it starts and ends in the title, in bytes
    start: usize,
    end: usize,
}

/// Returns the words of the text. An apostrophe belongs to its word, so that "Canada's" isn't Canada.
fn words_in(text: &str) -> Vec<Word> {
    const APOSTROPHES: [char; 5] = ['\'', '’', '‘', 'ʼ', 'ʻ'];
    // Without its marks, a word such as हिन्दी would be several
    let is_in_word =
        |c: char| c.is_alphanumeric() || is_combining_mark(c) || APOSTROPHES.contains(&c);

    let mut words = Vec::new();
    let mut end = 0;
    while let Some(offset) = text[end..].find(char::is_alphanumeric) {
        let start = end + offset;
        end = text[start..]
            .find(|c| !is_in_word(c))
            .map_or(text.len(), |length| start + length);
        words.push(Word {
            folded: fold(&text[start..end]).replace(APOSTROPHES, ""),
            start,
            end,
        });
    }
    words
}

/// Returns the words of a name, in lowercase and without accents: "Norwegian Bokmål" → `norwegian`,
/// `bokmal`.
fn folded_words(name: &str) -> Vec<String> {
    words_in(name).into_iter().map(|word| word.folded).collect()
}

/// Returns whether the words start with those of the name.
fn starts_with_name(words: &[Word], name: &[String]) -> bool {
    words.len() >= name.len()
        && words
            .iter()
            .zip(name)
            .all(|(word, known)| word.folded == *known)
}

/// Returns how many of the title's words, from the first of these, are a code that repeats the tag:
/// the tag itself, its language, such as `fre` for `fr-CA`, or its script or region, such as `CA`.
fn count_words_of_code(title: &str, words: &[Word], tag: &str) -> Option<usize> {
    let language = language_of(tag);
    // Codes are often words too, such as "No" in "No music" and "us"
    let is_language_code = |text: &str| {
        let is_in_one_case = text == text.to_lowercase() || text == text.to_uppercase();
        is_in_one_case && canonical_tag(text).as_deref() == Some(language)
    };
    let is_region_code = |text: &str| tag.split('-').skip(1).any(|subtag| subtag == text);

    // The longest first, such as the three words of `zh-Hant-HK`
    (1..=words.len().min(3)).rev().find(|count| {
        let text = &title[words[0].start..words[count - 1].end];
        let is_whole_tag = *count > 1 && canonical_tag(text).as_deref() == Some(tag);
        is_whole_tag || is_language_code(text) || is_region_code(text)
    })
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

/// Returns CLDR's name for the language, script and region, such as "French (Canada)", or as a
/// dialect "Canadian French". None for a rare language it doesn't name.
fn cldr_name(
    id: LanguageIdentifier,
    preferences: DisplayNamesPreferences,
    language_display: LanguageDisplay,
) -> Option<String> {
    let mut options = LanguageIdentifierDisplayNameOptions::default();
    options.language_display = Some(language_display);
    let name = LanguageIdentifierDisplayName::try_new_heavy(preferences, id, options).ok()?;
    let name = name.as_borrowed();

    // Fails when it only has the code to write
    let written = name.try_write_to_string().ok()?;
    Some(written.into_owned())
}

/// Returns ISO 639's English name for a language, which has some that CLDR lacks.
fn iso_name(language: Language) -> Option<String> {
    isolang::Language::from_639_3(language.as_str()).map(|language| language.to_name().to_owned())
}

/// Returns the canonical tag as ICU4X takes it.
fn language_id(tag: &str) -> LanguageIdentifier {
    tag.parse().unwrap_or(LanguageIdentifier::UNKNOWN)
}

/// Returns the text with its first letter in upper case.
fn capitalized(text: &str) -> String {
    let mut characters = text.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().chain(characters).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn audio(language: Option<&str>, title: Option<&str>) -> AudioTrack {
        AudioTrack {
            stream_index: 1,
            codec: "aac".to_owned(),
            language: language.map(ToOwned::to_owned),
            title: title.map(ToOwned::to_owned),
            channels: Some(2),
            is_default: false,
            is_commentary: false,
            is_audio_description: false,
        }
    }

    fn commentary(track: AudioTrack) -> AudioTrack {
        AudioTrack {
            is_commentary: true,
            ..track
        }
    }

    fn audio_description(track: AudioTrack) -> AudioTrack {
        AudioTrack {
            is_audio_description: true,
            ..track
        }
    }

    fn text(language: &str) -> TextTrack {
        TextTrack {
            stream_index: 1,
            codec: "subrip".to_owned(),
            language: Some(language.to_owned()),
            title: None,
            is_default: false,
            is_forced: false,
            is_sdh: false,
        }
    }

    fn forced(language: &str) -> TextTrack {
        TextTrack {
            is_forced: true,
            ..text(language)
        }
    }

    fn sdh(language: &str) -> TextTrack {
        TextTrack {
            is_sdh: true,
            ..text(language)
        }
    }

    /// The name of an Audio Track with this language and title, alone in the file of an English film.
    fn dub_name(language: &str, title: &str, locale: Locale) -> String {
        audio_name(&audio(Some(language), Some(title)), Some("en"), locale)
    }

    fn audio_name(track: &AudioTrack, original_language: Option<&str>, locale: Locale) -> String {
        audio_track_names([track], original_language, locale).remove(0)
    }

    fn text_name(track: &TextTrack, locale: Locale) -> String {
        text_track_names([track], locale).remove(0)
    }

    #[test]
    fn names_the_audio_of_common_files() {
        use Locale::{EnUs, FrFr, PlPl};

        let track = |language, title| audio(Some(language), title);
        let names = [
            (
                track("fr-CA", Some("French (Canadien)")),
                "no",
                EnUs,
                "French (Canada)",
            ),
            (
                track("nn", None),
                "no",
                EnUs,
                "Norwegian Nynorsk - Original",
            ),
            (
                track("nn", None),
                "no",
                FrFr,
                "Norvégien nynorsk - Original",
            ),
            (
                track("nn", None),
                "no",
                PlPl,
                "Norweski (nynorsk) - Oryginalny",
            ),
            (
                track("fr-CA", Some("VFQ")),
                "en",
                EnUs,
                "French (Canada, VFQ)",
            ),
            (
                track("fr-CA", Some("Français VFQ")),
                "en",
                EnUs,
                "French (Canada, VFQ)",
            ),
            (track("fr-CA", None), "en", FrFr, "Français (Canada)"),
            (
                track("en", Some("English")),
                "en",
                EnUs,
                "English - Original",
            ),
            (
                track("en", Some("English (Original) 5.1")),
                "en",
                EnUs,
                "English (5.1) - Original",
            ),
            (
                commentary(track("en", Some("Director's Commentary"))),
                "en",
                EnUs,
                "English (Director's Commentary)",
            ),
            (
                commentary(track("en", None)),
                "en",
                EnUs,
                "English (Commentary)",
            ),
            (
                commentary(track("en", None)),
                "en",
                FrFr,
                "Anglais (Commentaire)",
            ),
            (
                commentary(track("en", None)),
                "en",
                PlPl,
                "Angielski (Komentarz)",
            ),
            (
                audio_description(track("en", Some("English"))),
                "en",
                EnUs,
                "English (Audio description)",
            ),
            (
                commentary(track("en-GB", Some("English 5.1"))),
                "en",
                EnUs,
                "English (United Kingdom, Commentary, 5.1)",
            ),
            (audio(None, None), "ja", EnUs, "Japanese - Original"),
            (
                track("es-419", Some("Latin American Spanish")),
                "en",
                EnUs,
                "Spanish (Latin America)",
            ),
            (
                track("no", Some("Norsk Bokmål")),
                "en",
                EnUs,
                "Norwegian (Bokmål)",
            ),
            (
                track("zh-Hant-HK", None),
                "en",
                EnUs,
                "Chinese (Traditional, Hong Kong SAR China)",
            ),
        ];

        for (track, original_language, locale, name) in names {
            assert_eq!(audio_name(&track, Some(original_language), locale), name);
        }
        assert_eq!(
            audio_name(&audio(None, None), None, EnUs),
            "Unknown language"
        );
        assert_eq!(
            audio_track_names([&track("en", None), &track("en", None)], Some("en"), EnUs),
            ["English - Original", "English 2 - Original"]
        );
    }

    #[test]
    fn names_the_language_then_the_region_in_the_locale() {
        let names = |language| Locale::ALL.map(|locale| dub_name(language, "", locale));

        assert_eq!(
            names("fr-CA"),
            ["French (Canada)", "Français (Canada)", "Francuski (Kanada)"]
        );
        assert_eq!(
            names("nn"),
            [
                "Norwegian Nynorsk",
                "Norvégien nynorsk",
                "Norweski (nynorsk)"
            ]
        );
        assert_eq!(names("fa"), ["Persian", "Persan", "Perski"]);
        // In one pair of parentheses, and brackets within
        assert_eq!(
            names("zh-Hant-HK"),
            [
                "Chinese (Traditional, Hong Kong SAR China)",
                "Chinois (traditionnel, R.A.S. chinoise de Hong Kong)",
                "Chiński (tradycyjne, SRA Hongkong [Chiny])",
            ]
        );
        assert_eq!(
            dub_name("nb-NO", "", Locale::PlPl),
            "Norweski (bokmål, Norwegia)"
        );
    }

    #[test]
    fn never_shows_a_code() {
        for language in isolang::languages() {
            let code = language.to_639_1().unwrap_or(language.to_639_3());
            for locale in Locale::ALL {
                let id = LanguageIdentifier::from(code.parse::<Language>().unwrap());
                let preferences =
                    DisplayNamesPreferences::from(&language_id(locale.language_tag()));
                let has_name = cldr_name(id, preferences, LanguageDisplay::Standard).is_some();

                assert!(has_name || code.len() == 3, "{code} in {locale:?}");
                assert!(
                    has_name || iso_name(code.parse().unwrap()).is_some(),
                    "{code}"
                );
            }
        }
        // One that CLDR doesn't name: ISO does, in English
        assert_eq!(dub_name("aaa", "", Locale::FrFr), "Ghotuo");
        // TMDB's own code, which isn't a language's
        assert_eq!(
            audio_name(&audio(None, None), Some("cn"), Locale::EnUs),
            "Unknown language - Original"
        );
        // Nor does its region say anything
        assert_eq!(text_name(&text("cn-HK"), Locale::EnUs), "Unknown language");
    }

    #[test]
    fn leaves_out_a_title_that_only_repeats_the_language_and_region() {
        let repeating = [
            ("fr-CA", "French (Canadien)", "French (Canada)"),
            ("fr-CA", "Français québécois", "French (Canada)"),
            ("fr-CA", "FRE - fr-CA", "French (Canada)"),
            // An accent apart from its letter
            ("fr-CA", "Franc\u{327}ais", "French (Canada)"),
            (
                "es-419",
                "Latin American Spanish",
                "Spanish (Latin America)",
            ),
            ("es-419", "Español (Latino)", "Spanish (Latin America)"),
            ("es-ES", "Castellano", "Spanish (Spain)"),
            ("pt-PT", "European Portuguese", "Portuguese (Portugal)"),
            ("pt-BR", "Português Brasileiro", "Portuguese (Brazil)"),
            ("en-GB", "British English", "English (United Kingdom)"),
            ("en-GB", "English [UK]", "English (United Kingdom)"),
            ("zh-Hans", "Simplified Chinese", "Chinese (Simplified)"),
            ("ja", "日本語", "Japanese"),
            ("nb", "Norwegian", "Norwegian Bokmål"),
            ("nb", "Norsk Bokmål", "Norwegian Bokmål"),
            ("nb-NO", "Norsk", "Norwegian Bokmål (Norway)"),
            // The whole name of a region, not only its first word
            (
                "es-419",
                "Spanish (Latin American)",
                "Spanish (Latin America)",
            ),
            ("en-GB", "English (British)", "English (United Kingdom)"),
            ("en-US", "US English", "English (United States)"),
            // Codes
            ("pt-BR", "pt-br", "Portuguese (Brazil)"),
            (
                "zh-Hant-HK",
                "zh-Hant-HK",
                "Chinese (Traditional, Hong Kong SAR China)",
            ),
            // Marks that are no letters
            ("hi", "हिन्दी", "Hindi"),
            ("ta", "தமிழ்", "Tamil"),
            // The language's own name in its script and region
            ("zh-Hant", "繁體中文", "Chinese (Traditional)"),
            ("zh-Hant", "中文（繁體）", "Chinese (Traditional)"),
            ("sr-Latn", "Srpski", "Serbian (Latin)"),
            ("sr-Latn", "Српски", "Serbian (Latin)"),
            ("pt-PT", "Português Europeu", "Portuguese (Portugal)"),
            // In the language of another Locale
            ("de", "Allemand", "German"),
            ("de", "", "German"),
            ("de", " - ", "German"),
        ];

        for (language, title, name) in repeating {
            let track = audio(Some(language), Some(title));
            assert_eq!(
                audio_name(&track, Some("ko"), Locale::EnUs),
                name,
                "{title}"
            );
        }
    }

    #[test]
    fn keeps_what_a_title_adds_in_the_same_parentheses() {
        let adding = [
            ("fr-CA", "VFQ", "French (Canada, VFQ)"),
            ("fr-CA", "Français VFQ", "French (Canada, VFQ)"),
            ("fr-FR", "French - VFF", "French (France, VFF)"),
            ("de", "German: 5.1", "German (5.1)"),
            ("de", "German (5.1 Surround)", "German (5.1 Surround)"),
            ("de", "German (2001) (5.1)", "German (2001 [5.1])"),
            // Another form of the language than the one its tag gives
            ("no", "Norsk Bokmål", "Norwegian (Bokmål)"),
            // Another language than its tag's
            ("de", "English", "German (English)"),
            // A phrase that says the language later stays whole
            ("de", "Mix in German", "German (Mix in German)"),
            // HLS can't write quotes and line breaks
            ("de", "The \"long\"\r\ncut\n", "German (The long cut)"),
            ("de", "German 5.1 \"", "German (5.1)"),
            ("de", "German (5.1) \"", "German (5.1)"),
            ("de", "German (5.1 )", "German (5.1)"),
            ("hi", "हिन्दी 5.1", "Hindi (5.1)"),
        ];

        for (language, title, name) in adding {
            let track = audio(Some(language), Some(title));
            assert_eq!(
                audio_name(&track, Some("ko"), Locale::EnUs),
                name,
                "{title}"
            );
        }
    }

    #[test]
    fn keeps_a_title_that_only_starts_like_a_known_name() {
        let kept = [
            ("en-US", "E-AC-3 5.1", "English (United States, E-AC-3 5.1)"),
            (
                "en-US",
                "English E-AC-3 5.1",
                "English (United States, E-AC-3 5.1)",
            ),
            (
                "en-US",
                "U.S. Theatrical",
                "English (United States, U.S. Theatrical)",
            ),
            ("en-US", "E.U. Mix", "English (United States, E.U. Mix)"),
            ("en-GB", "R-Rated", "English (United Kingdom, R-Rated)"),
            ("en-GB", "U.S. Mix", "English (United Kingdom, U.S. Mix)"),
            (
                "en-GB",
                "United Mix",
                "English (United Kingdom, United Mix)",
            ),
            ("es-419", "D-Box", "Spanish (Latin America, D-Box)"),
            ("es-ES", "De cine", "Spanish (Spain, De cine)"),
            (
                "zh-Hant-HK",
                "A/V Mix",
                "Chinese (Traditional, Hong Kong SAR China, A/V Mix)",
            ),
            ("fr-CA", "Canada's Mix", "French (Canada, Canada's Mix)"),
            // Words that are also codes
            ("no", "No Music", "Norwegian (No Music)"),
            ("it", "It's Live", "Italian (It's Live)"),
            // The code of a language isn't its region
            ("ca", "Catalan (Canada)", "Catalan (Canada)"),
            ("fr", "French (Parisien)", "French (Parisien)"),
        ];

        for (language, title, name) in kept {
            let track = audio(Some(language), Some(title));
            assert_eq!(
                audio_name(&track, Some("ko"), Locale::EnUs),
                name,
                "{title}"
            );
        }
    }

    #[test]
    fn knows_the_own_name_of_each_language() {
        for language in isolang::languages() {
            let Some(code) = language.to_639_1() else {
                continue;
            };
            let id = language_id(code);
            let preferences = DisplayNamesPreferences::from(&id);
            let own_name = cldr_name(id, preferences, LanguageDisplay::Standard);

            if let Some(own_name) = own_name {
                assert_eq!(
                    dub_name(code, &own_name, Locale::EnUs),
                    dub_name(code, "", Locale::EnUs),
                    "{own_name}"
                );
            }
        }
    }

    #[test]
    fn marks_the_audio_in_the_original_language() {
        let nynorsk = audio(Some("nn"), None);
        assert_eq!(
            Locale::ALL.map(|locale| audio_name(&nynorsk, Some("no"), locale)),
            [
                "Norwegian Nynorsk - Original",
                "Norvégien nynorsk - Original",
                "Norweski (nynorsk) - Oryginalny",
            ]
        );

        let english = |title| audio_name(&audio(Some("en"), title), Some("en"), Locale::EnUs);
        assert_eq!(english(Some("English")), "English - Original");
        assert_eq!(
            english(Some("English (Original) 5.1")),
            "English (5.1) - Original"
        );
        // Whatever its region
        let quebec = audio(Some("fr-CA"), Some("VFQ"));
        assert_eq!(
            audio_name(&quebec, Some("fr"), Locale::EnUs),
            "French (Canada, VFQ) - Original"
        );
        // A title that says so of a dub
        assert_eq!(
            dub_name("fr", "French (Original)", Locale::EnUs),
            "French (Original)"
        );
        assert_eq!(
            audio_name(&audio(Some("en"), None), None, Locale::EnUs),
            "English"
        );
    }

    #[test]
    fn says_that_a_track_is_a_commentary_or_an_audio_description() {
        let names =
            |track: &AudioTrack| Locale::ALL.map(|locale| audio_name(track, Some("en"), locale));

        assert_eq!(
            names(&commentary(audio(Some("en"), None))),
            [
                "English (Commentary)",
                "Anglais (Commentaire)",
                "Angielski (Komentarz)"
            ]
        );
        assert_eq!(
            names(&audio_description(audio(Some("en"), Some("English")))),
            [
                "English (Audio description)",
                "Anglais (Audiodescription)",
                "Angielski (Audiodeskrypcja)",
            ]
        );
    }

    #[test]
    fn keeps_a_title_that_says_it_already() {
        let name = |track| audio_name(&track, Some("en"), Locale::FrFr);

        assert_eq!(
            name(commentary(audio(Some("en"), Some("Director's Commentary")))),
            "Anglais (Director's Commentary)"
        );
        assert_eq!(
            name(audio_description(audio(Some("en"), Some("English AD")))),
            "Anglais (AD)"
        );
        assert_eq!(
            name(commentary(audio(Some("pl"), Some("Komentarz reżysera")))),
            "Polonais (Komentarz reżysera)"
        );
    }

    #[test]
    fn names_the_kinds_of_text_tracks() {
        assert_eq!(text_name(&text("fr-CA"), Locale::EnUs), "French (Canada)");
        assert_eq!(text_name(&text("fa"), Locale::EnUs), "Persian");
        assert_eq!(
            text_name(&forced("fr-CA"), Locale::EnUs),
            "French (Canada, forced)"
        );
        assert_eq!(
            text_name(&sdh("fr-CA"), Locale::EnUs),
            "French (Canada, SDH)"
        );
        assert_eq!(
            Locale::ALL.map(|locale| text_name(&forced("nn"), locale)),
            [
                "Norwegian Nynorsk (forced)",
                "Norvégien nynorsk (forcés)",
                "Norweski (nynorsk, wymuszone)",
            ]
        );
    }

    #[test]
    fn numbers_the_tracks_that_share_a_name() {
        let english = audio(Some("en"), None);
        let tracks = [
            english.clone(),
            audio(Some("en"), Some("English")),
            commentary(english.clone()),
            audio(Some("fr"), None),
            commentary(english),
        ];

        assert_eq!(
            audio_track_names(&tracks, Some("en"), Locale::EnUs),
            [
                "English - Original",
                "English 2 - Original",
                "English (Commentary)",
                "French",
                "English (Commentary) 2",
            ]
        );
    }
}
