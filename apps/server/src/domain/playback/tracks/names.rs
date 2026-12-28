//! What the Player calls each track in the User's Locale: its language, then in one pair of
//! parentheses its script and region, and what sets it apart from the others in that language, such
//! as "French (Canada, VFQ)" or "English (SDH)". Original audio also says so: "English - Original".

use std::collections::HashSet;

use icu_locale::{
    LanguageIdentifier,
    names::{
        DisplayNamesPreferences, LanguageDisplay, LanguageIdentifierDisplayName,
        LanguageIdentifierDisplayNameOptions, RegionDisplayName, ScriptDisplayName,
    },
    subtags::Language,
};
use writeable::TryWriteable;

use crate::{
    domain::{
        accounts::preferences::Locale,
        library::tracks::{
            AudioTrack, TextTrack, Title, language_of, region_words, same_language,
            spoken_language_of, tag_in_title,
        },
    },
    utils::text::{fold_case_and_accents, folded_words},
};

/// Returns the name of each Audio Track in the Locale, in their order, no two alike.
///
/// Each comes with the language it counts as, which its file can leave out, or None when nothing
/// tells it.
pub(super) fn audio_track_names<'a>(
    tracks_with_languages: impl IntoIterator<Item = (&'a AudioTrack, Option<&'a str>)>,
    original_language: Option<&str>,
    locale: Locale,
) -> Vec<String> {
    let names = tracks_with_languages
        .into_iter()
        .map(|(track, language)| audio_track_name(track, language, original_language, locale));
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

/// Returns the name of the Audio Track in this language: the language, whether it's a commentary or
/// an audio description, and what its title adds to that. A commentary or an audio description is never
/// marked as original: that's the film's own sound.
fn audio_track_name(
    track: &AudioTrack,
    language: Option<&str>,
    original_language: Option<&str>,
    locale: Locale,
) -> TrackName {
    let is_original = track.is_dialogue()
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
        .and_then(|script| ScriptDisplayName::try_new_heavy(preferences, script).ok())
        .map(|name| name.to_string());
    let region = id
        .region
        .and_then(|region| RegionDisplayName::try_new_light(preferences, region).ok())
        .map(|name| name.to_string());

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

/// Returns what an Audio Track's title adds to its name, or None when it only repeats the track's
/// language, script or region. In French from Canada, "Français VFQ" adds "VFQ", and "French
/// (Canadien)" nothing.
///
/// A title that adds something loses at most the language's name at its start, or its code before a
/// codec, and brackets around all the rest: a repeated word is better than a damaged title.
fn title_addition(title: &str, language: Option<&str>, is_original: bool) -> Option<String> {
    // HLS can't write quotes and line breaks
    let title = title.replace('"', "");
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");

    let language_names = language.map(names_of_language).unwrap_or_default();
    let mut known_words: HashSet<String> = language_names
        .iter()
        .flat_map(|name| folded_words(name))
        .collect();
    if let Some(tag) = language {
        known_words.extend(region_words(tag).into_iter().map(ToOwned::to_owned));
    }
    if is_original {
        known_words.extend(Locale::ALL.map(|locale| fold_case_and_accents(original_name(locale))));
    }

    let has_only_known_words = folded_words(&title)
        .iter()
        .all(|word| known_words.contains(word));
    if has_only_known_words || language.is_some_and(|tag| is_code_of(&title, tag)) {
        return None;
    }

    let addition = language
        .and_then(|tag| without_leading_code(&title, tag))
        .unwrap_or_else(|| without_leading_name(&title, &language_names));
    Some(without_brackets_around(addition).to_owned())
}

/// Returns whether the text is this tag, or a code of its language, such as "FRE" for `fr-CA`.
fn is_code_of(text: &str, tag: &str) -> bool {
    tag_in_title(text).is_some_and(|title_tag| {
        [tag, language_of(tag), spoken_language_of(tag)].contains(&title_tag.as_str())
    })
}

/// Returns the title without the code of the track's language that it starts with, or None unless
/// the code is in capitals and before a codec or channels: "FR EAC3 2.0" → "EAC3 2.0". Codes are
/// often words too, such as "NO" in "NO MUSIC", or parts of a codec, such as "HE" in "HE-AAC".
fn without_leading_code<'a>(title: &'a str, tag: &str) -> Option<&'a str> {
    let (code, rest) = title.split_once([' ', '-'])?;
    let rest = rest.strip_prefix("- ").unwrap_or(rest);

    let is_code = code.chars().all(|c| c.is_ascii_uppercase()) && is_code_of(code, tag);
    let is_before_codec =
        starts_with_codec_or_channels(rest) && !starts_with_codec_or_channels(title);
    (is_code && is_before_codec).then_some(rest)
}

/// Returns whether the text starts with an audio codec, such as "AC3" or "DDP5.1", or with a number
/// of channels, such as "5.1".
fn starts_with_codec_or_channels(text: &str) -> bool {
    const CODECS: [&str; 18] = [
        "aac", "he-aac", "ac3", "ac-3", "eac3", "e-ac3", "eac-3", "e-ac-3", "dd", "ddp", "dolby",
        "dts", "truehd", "flac", "mp3", "opus", "pcm", "lpcm",
    ];

    let text = text.to_ascii_lowercase();
    let is_codec = CODECS.iter().any(|codec| {
        text.strip_prefix(codec)
            .is_some_and(|rest| !rest.starts_with(char::is_alphabetic))
    });
    let is_channels = matches!(text.as_bytes(), [b'1'..=b'9', b'.', b'0'..=b'9', ..]);
    is_codec || is_channels
}

/// Returns the names that a title can give this language, alone or with its script and region: in
/// every Locale and in the language itself, in lowercase and without accents. For `fr-CA`, these are
/// "french", "french (canada)", "canadian french", "francais" and others.
fn names_of_language(tag: &str) -> Vec<String> {
    let id = language_id(tag);
    let language = LanguageIdentifier::from(id.language);
    // "Norwegian" also names Bokmål
    let spoken_language = language_id(spoken_language_of(tag));
    // The language's own names depend on its script and region, as 繁體中文 does
    let locales = Locale::ALL
        .map(|locale| language_id(locale.language_tag()))
        .into_iter()
        .chain([id.clone(), language.clone()]);

    let mut names: Vec<String> = Vec::new();
    for locale in locales {
        let preferences = DisplayNamesPreferences::from(&locale);
        let ids_and_displays = [
            (&language, LanguageDisplay::Standard),
            (&spoken_language, LanguageDisplay::Standard),
            (&id, LanguageDisplay::Standard),
            (&id, LanguageDisplay::Dialect),
        ];
        names.extend(
            ids_and_displays
                .into_iter()
                .filter_map(|(id, display)| cldr_name(id.clone(), preferences, display)),
        );
    }
    names.extend(iso_name(id.language));

    names
        .iter()
        .map(|name| fold_case_and_accents(name))
        .collect()
}

/// Returns the title without the language's name that it starts with, the longest one, and the
/// separator after it: "English - Director's Cut" → "Director's Cut". The names are in lowercase and
/// without accents.
fn without_leading_name<'a>(title: &'a str, language_names: &[String]) -> &'a str {
    title
        .char_indices()
        .rev()
        .find_map(|(end, _)| {
            let (start, rest) = title.split_at(end);
            let rest = after_separator(rest)?;
            language_names
                .contains(&fold_case_and_accents(start))
                .then_some(rest)
        })
        .unwrap_or(title)
}

/// Returns the text after the separator it starts with: one of these marks and a space, a space
/// before a letter or a digit, or nothing before a bracket. None when it goes on otherwise, as in
/// "French-speaking" and "French / English".
fn after_separator(text: &str) -> Option<&str> {
    const MARKS: [char; 8] = ['-', '–', '—', ':', ',', '|', '·', '•'];

    let after_space = text.trim_start();
    let after_mark = after_space
        .strip_prefix(MARKS)
        .and_then(|rest| rest.strip_prefix(' '));
    let starts_with_bracket = BRACKETS
        .iter()
        .any(|(open, _)| after_space.starts_with(*open));
    let starts_with_word = text
        .strip_prefix(' ')
        .is_some_and(|rest| rest.starts_with(char::is_alphanumeric));

    after_mark.or_else(|| (starts_with_bracket || starts_with_word).then_some(after_space))
}

/// The brackets that titles have, in several scripts
const BRACKETS: [(char, char); 10] = [
    ('(', ')'),
    ('[', ']'),
    ('{', '}'),
    ('（', '）'),
    ('［', '］'),
    ('【', '】'),
    ('「', '」'),
    ('『', '』'),
    ('〔', '〕'),
    ('《', '》'),
];

/// Returns the text without the pair of brackets around all of it: "(5.1)" → "5.1".
fn without_brackets_around(text: &str) -> &str {
    let inside_brackets = BRACKETS.iter().find_map(|(open, close)| {
        let inside = text.strip_prefix(*open)?.strip_suffix(*close)?;

        // "(2001) (5.1)" has two pairs: the first bracket closes before the end
        let mut depth = 0;
        let closes_early = inside.chars().any(|c| {
            if c == *open {
                depth += 1;
            } else if c == *close {
                depth -= 1;
            }
            depth < 0
        });
        let is_one_pair = !closes_early && depth == 0;
        is_one_pair.then_some(inside.trim())
    });
    inside_brackets.unwrap_or(text)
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
    let code = language.as_str();
    isolang::Language::from_639_1(code)
        .or_else(|| isolang::Language::from_639_3(code))
        .map(|language| language.to_name().to_owned())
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

    /// The names of the Audio Tracks, whose tags give the languages they count as.
    fn names_of<'a>(
        tracks: impl IntoIterator<Item = &'a AudioTrack>,
        original_language: Option<&str>,
        locale: Locale,
    ) -> Vec<String> {
        let tracks_with_languages = tracks
            .into_iter()
            .map(|track| (track, track.language.as_deref()));
        audio_track_names(tracks_with_languages, original_language, locale)
    }

    fn audio_name(track: &AudioTrack, original_language: Option<&str>, locale: Locale) -> String {
        names_of([track], original_language, locale).remove(0)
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
                "English ([Original] 5.1) - Original",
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
            names_of([&track("en", None), &track("en", None)], Some("en"), EnUs),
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
            audio_name(&audio(Some("cn"), None), Some("cn"), Locale::EnUs),
            "Unknown language - Original"
        );
        // Nor does its region say anything
        assert_eq!(text_name(&text("cn-HK"), Locale::EnUs), "Unknown language");
        // A script and a region that nothing names
        assert_eq!(text_name(&text("en-Qaaa-QM"), Locale::EnUs), "English");
    }

    /// Asserts the name in English of each track with this language and title, in a file whose
    /// original language is another one.
    fn assert_names(tracks: &[(&str, &str, &str)]) {
        for (language, title, name) in tracks {
            let track = audio(Some(language), Some(title));
            assert_eq!(
                audio_name(&track, Some("ko"), Locale::EnUs),
                *name,
                "{language} {title}"
            );
        }
    }

    #[test]
    fn leaves_out_a_title_that_only_repeats_the_language_script_and_region() {
        assert_names(&[
            ("fr-CA", "French (Canadien)", "French (Canada)"),
            ("fr-CA", "Français québécois", "French (Canada)"),
            // An accent apart from its letter
            ("fr-CA", "Franc\u{327}ais", "French (Canada)"),
            (
                "es-419",
                "Latin American Spanish",
                "Spanish (Latin America)",
            ),
            (
                "es-419",
                "Spanish (Latin American)",
                "Spanish (Latin America)",
            ),
            ("es-419", "Español (Latino)", "Spanish (Latin America)"),
            ("es-ES", "Castellano", "Spanish (Spain)"),
            ("pt-PT", "European Portuguese", "Portuguese (Portugal)"),
            ("fr-FR", "European", "French (France)"),
            ("es-ES", "European", "Spanish (Spain)"),
            ("pt-PT", "European", "Portuguese (Portugal)"),
            ("pt-PT", "Português Europeu", "Portuguese (Portugal)"),
            ("pt-BR", "Português Brasileiro", "Portuguese (Brazil)"),
            ("en-GB", "British English", "English (United Kingdom)"),
            ("en-GB", "English (British)", "English (United Kingdom)"),
            ("nb", "Norwegian", "Norwegian Bokmål"),
            ("nb", "Norsk Bokmål", "Norwegian Bokmål"),
            ("nb-NO", "Norsk", "Norwegian Bokmål (Norway)"),
            // In the language of another Locale
            ("de", "Allemand", "German"),
            // In the language itself, and its script
            ("ja", "日本語", "Japanese"),
            ("hi", "हिन्दी", "Hindi"),
            ("ta", "தமிழ்", "Tamil"),
            ("zh-Hans", "Simplified Chinese", "Chinese (Simplified)"),
            ("zh-Hant", "繁體中文", "Chinese (Traditional)"),
            ("zh-Hant", "中文（繁體）", "Chinese (Traditional)"),
            ("sr-Latn", "Srpski", "Serbian (Latin)"),
            ("sr-Latn", "Српски", "Serbian (Latin)"),
            // As ISO names it, unlike CLDR
            ("el", "Modern Greek", "Greek"),
            ("pa", "Panjabi", "Punjabi"),
            // Codes and tags
            ("fr-CA", "FRE", "French (Canada)"),
            ("fr-CA", "fr-CA", "French (Canada)"),
            ("pt-BR", "pt-br", "Portuguese (Brazil)"),
            ("nb", "NOR", "Norwegian Bokmål"),
            (
                "zh-Hant-HK",
                "zh-Hant-HK",
                "Chinese (Traditional, Hong Kong SAR China)",
            ),
            // Nothing at all
            ("de", "", "German"),
            ("de", " - ", "German"),
            ("de", "German -", "German"),
        ]);
    }

    #[test]
    fn cuts_the_name_of_the_language_that_a_title_starts_with() {
        assert_names(&[
            ("fr-CA", "Français VFQ", "French (Canada, VFQ)"),
            ("fr-CA", "Francais VFQ", "French (Canada, VFQ)"),
            ("fr-CA", "Canadian French 5.1", "French (Canada, 5.1)"),
            ("fr-CA", "French (Canada) 5.1", "French (Canada, 5.1)"),
            ("fr-FR", "French - VFF", "French (France, VFF)"),
            ("en", "English 5.1", "English (5.1)"),
            ("en", "English - Director's Cut", "English (Director's Cut)"),
            ("en", "English E-AC-3 5.1", "English (E-AC-3 5.1)"),
            ("de", "German: 5.1", "German (5.1)"),
            ("hi", "हिन्दी 5.1", "Hindi (5.1)"),
            ("he", "Hebrew HE-AAC 5.1", "Hebrew (HE-AAC 5.1)"),
            // The longest one, and Norwegian for Bokmål
            ("nb", "Norwegian Bokmål 5.1", "Norwegian Bokmål (5.1)"),
            ("nb", "Norsk 5.1", "Norwegian Bokmål (5.1)"),
            // Another form of the language than the one its tag gives
            ("no", "Norsk Bokmål", "Norwegian (Bokmål)"),
            // Once
            ("en", "English English 5.1", "English (English 5.1)"),
            // What follows stays as it is
            ("en", "English • 5.1", "English (5.1)"),
            ("en", "English · 5.1", "English (5.1)"),
            // With either apostrophe
            (
                "es-419",
                "Espagnol d'Amérique latine 5.1",
                "Spanish (Latin America, 5.1)",
            ),
            ("es-ES", "Espagnol d’Espagne 5.1", "Spanish (Spain, 5.1)"),
            (
                "en-US",
                "English Us and Them",
                "English (United States, Us and Them)",
            ),
        ]);
    }

    #[test]
    fn cuts_the_code_of_the_language_before_a_codec_or_channels() {
        assert_names(&[
            ("fr", "FR EAC3 2.0", "French (EAC3 2.0)"),
            ("en", "EN AC3 5.1", "English (AC3 5.1)"),
            ("fr", "FR-DTS", "French (DTS)"),
            ("fr", "FR - DTS", "French (DTS)"),
            ("ja", "JAP-DTS", "Japanese (DTS)"),
            ("de", "GER DTS-HD MA 5.1", "German (DTS-HD MA 5.1)"),
            ("en-US", "ENG DDP5.1", "English (United States, DDP5.1)"),
            ("fr", "FRE 5.1", "French (5.1)"),
            ("nb", "NOR 5.1", "Norwegian Bokmål (5.1)"),
            ("he", "HE E-AC-3 5.1", "Hebrew (E-AC-3 5.1)"),
        ]);
    }

    #[test]
    fn takes_off_the_brackets_around_all_that_a_title_adds() {
        assert_names(&[
            ("en", "(5.1)", "English (5.1)"),
            ("en", "English (5.1)", "English (5.1)"),
            ("en", "English(5.1)", "English (5.1)"),
            ("en", "English - [5.1]", "English (5.1)"),
            ("en", "English {5.1}", "English (5.1)"),
            ("en", "English ( 5.1 )", "English (5.1)"),
            ("ja", "日本語（5.1）", "Japanese (5.1)"),
            ("ja", "日本語（吹替）", "Japanese (吹替)"),
            ("ja", "日本語【5.1ch】", "Japanese (5.1ch)"),
            ("zh", "中文（国语）", "Chinese (国语)"),
            // Not around all of it, or not the only ones: as CLDR writes them within others
            ("en", "(5.1) Surround", "English ([5.1] Surround)"),
            ("en", "English ( 5.1 ) Atmos", "English ([ 5.1 ] Atmos)"),
            ("de", "German (2001) (5.1)", "German ([2001] [5.1])"),
            ("de", "German (5.1 (Atmos))", "German (5.1 [Atmos])"),
            ("de", "German ((5.1)", "German ([[5.1])"),
            (
                "zh-Hans",
                "中文（简体、5.1）",
                "Chinese (Simplified, 简体、5.1)",
            ),
        ]);
    }

    #[test]
    fn keeps_a_title_that_says_something_else_as_it_is() {
        assert_names(&[
            ("fr-CA", "VFQ", "French (Canada, VFQ)"),
            ("de", "English", "German (English)"),
            ("de", "Mix in German", "German (Mix in German)"),
            ("ca", "Catalan (Canada)", "Catalan (Canada)"),
            // The name of the language in another word, or without a space after it
            (
                "en",
                "English-language 5.1",
                "English (English-language 5.1)",
            ),
            ("en", "English/French", "English (English/French)"),
            ("en", "English / French", "English (English / French)"),
            ("en", "English & French", "English (English & French)"),
            (
                "en",
                "English + Commentary",
                "English (English + Commentary)",
            ),
            ("en", "English -3dB Mix", "English (English -3dB Mix)"),
            (
                "fr-CA",
                "Français « VFQ »",
                "French (Canada, Français « VFQ »)",
            ),
            ("ja", "日本語5.1", "Japanese (日本語5.1)"),
            // Codes
            ("fr-CA", "FRE - fr-CA", "French (Canada, FRE - fr-CA)"),
            ("fr-CA", "fr-FR", "French (Canada, fr-FR)"),
            ("es-ES", "es-419 5.1", "Spanish (Spain, es-419 5.1)"),
            ("en-GB", "en-US", "English (United Kingdom, en-US)"),
            ("zh-Hans", "zh-Hant", "Chinese (Simplified, zh-Hant)"),
            ("en", "EN/FR", "English (EN/FR)"),
            ("fr", "FR VFI", "French (FR VFI)"),
            ("fr", "fr EAC3 2.0", "French (fr EAC3 2.0)"),
            ("fr", "EN EAC3 2.0", "French (EN EAC3 2.0)"),
            // Words that look like codes
            ("he", "HE-AAC", "Hebrew (HE-AAC)"),
            ("he", "HE-AAC 5.1", "Hebrew (HE-AAC 5.1)"),
            ("hi", "HI-RES 5.1", "Hindi (HI-RES 5.1)"),
            ("en", "en-Atmos", "English (en-Atmos)"),
            ("en", "en-2001", "English (en-2001)"),
            (
                "en-US",
                "en-US-Stereo",
                "English (United States, en-US-Stereo)",
            ),
            ("fr-CA", "fr-CA-Atmos", "French (Canada, fr-CA-Atmos)"),
            ("no", "No Music", "Norwegian (No Music)"),
            ("no", "NO MUSIC", "Norwegian (NO MUSIC)"),
            ("no", "No-Subs", "Norwegian (No-Subs)"),
            ("en", "en-Mono", "English (en-Mono)"),
            ("en", "en-640", "English (en-640)"),
            ("no", "No-Music", "Norwegian (No-Music)"),
            ("no", "no-dialogue", "Norwegian (no-dialogue)"),
            ("de", "de-noised", "German (de-noised)"),
            ("it", "It's Live", "Italian (It's Live)"),
            // Regions
            (
                "en-US",
                "Us and Them",
                "English (United States, Us and Them)",
            ),
            ("en-US", "Us (5.1)", "English (United States, Us [5.1])"),
            ("en-US", "US/UK Mix", "English (United States, US/UK Mix)"),
            (
                "en-US",
                "U.S. Theatrical",
                "English (United States, U.S. Theatrical)",
            ),
            (
                "en-GB",
                "United Mix",
                "English (United Kingdom, United Mix)",
            ),
            ("fr-CA", "Canada's Mix", "French (Canada, Canada's Mix)"),
            ("la-IT", "It is Live", "Latin (Italy, It is Live)"),
            ("es-ES", "De cine", "Spanish (Spain, De cine)"),
            // Marks
            ("en", "E-AC-3 5.1", "English (E-AC-3 5.1)"),
            ("en", "-3dB Mix", "English (-3dB Mix)"),
            ("en", "#1 Mix", "English (#1 Mix)"),
            ("en", "“Theatrical”", "English (“Theatrical”)"),
            ("en", "'Theatrical' Cut", "English ('Theatrical' Cut)"),
            // HLS can't write quotes and line breaks
            ("de", "The \"long\"\r\ncut\n", "German (The long cut)"),
            ("de", "German (5.1) \"", "German (5.1)"),
        ]);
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
        assert_eq!(english(Some("English (Original)")), "English - Original");
        assert_eq!(
            english(Some("English (Original) 5.1")),
            "English ([Original] 5.1) - Original"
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
            names_of(&tracks, Some("en"), Locale::EnUs),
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
