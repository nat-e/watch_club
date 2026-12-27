//! What the Player calls each track in the User's Locale: its language, then in one pair of
//! parentheses its script and region, and what sets it apart from the others in that language, such
//! as "French (Canada, VFQ)" or "English (SDH)". Original audio also says so: "English - Original".

use std::{collections::HashSet, iter};

use icu_locale::{
    LanguageIdentifier,
    names::{
        DisplayNamesPreferences, LanguageDisplay, LanguageIdentifierDisplayName,
        LanguageIdentifierDisplayNameOptions, RegionDisplayName, ScriptDisplayName,
    },
    subtags::Language,
};
use writeable::TryWriteable;

use crate::domain::{
    accounts::preferences::Locale,
    library::tracks::{
        AudioTrack, TextTrack,
        languages::same_language,
        titles::{Title, title_addition},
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
    ///
    /// It leaves out the quotes and line breaks of the file's title, which HLS can't write.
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

        let name = parts.join(" ").replace('"', "");
        name.split_whitespace().collect::<Vec<_>>().join(" ")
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
        let mut known_names = language.map(names_of_language).unwrap_or_default();
        if is_original {
            known_names.extend(Locale::ALL.map(|locale| original_name(locale).to_owned()));
        }
        name.qualifiers
            .extend(title_addition(title, language, &known_names));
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
/// "Portuguese" with "Brazil", or CLDR's name for an unknown language without one.
fn named_after_language(tag: Option<&str>, locale: Locale) -> TrackName {
    let id = tag.map_or(LanguageIdentifier::UNKNOWN, language_id);
    let preferences = DisplayNamesPreferences::from(&language_id(locale.language_tag()));
    let standard_name = |id| cldr_name(id, preferences, LanguageDisplay::Standard);
    let full_name = standard_name(LanguageIdentifier::from(id.language))
        .or_else(|| iso_name(id.language))
        .or_else(|| standard_name(LanguageIdentifier::UNKNOWN))
        .unwrap_or_default();

    // Polish has parentheses in some languages' names, such as "norweski (bokmål)"
    let (name, written_form) = full_name
        .strip_suffix(')')
        .and_then(|name| name.split_once(" ("))
        .map_or((full_name.as_str(), None), |(name, written_form)| {
            (name, Some(written_form.to_owned()))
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
        qualifiers: [written_form, script, region]
            .into_iter()
            .flatten()
            .collect(),
        ending: None,
    }
}

/// Returns the names that a file's title can give this language and its region, in every Locale and
/// in the language itself, such as "French (Canada)", "Canadian French" and "français canadien".
fn names_of_language(tag: &str) -> Vec<String> {
    let id = language_id(tag);
    let locales = Locale::ALL.map(|locale| language_id(locale.language_tag()));

    locales
        .into_iter()
        .chain(iter::once(LanguageIdentifier::from(id.language)))
        .flat_map(|locale| {
            let preferences = DisplayNamesPreferences::from(&locale);
            let short_region = id.region.map(|region| {
                RegionDisplayName::new_short_light_with_fallback(preferences, region).to_string()
            });
            [
                cldr_name(id.clone(), preferences, LanguageDisplay::Standard),
                cldr_name(id.clone(), preferences, LanguageDisplay::Dialect),
                short_region,
            ]
        })
        .flatten()
        .chain(iso_name(id.language))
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

    const LOCALES: [Locale; 3] = Locale::ALL;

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
    fn names_the_language_then_the_region_in_the_locale() {
        let names = |language| LOCALES.map(|locale| dub_name(language, "", locale));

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
            for locale in LOCALES {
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
    fn marks_the_audio_in_the_original_language() {
        let nynorsk = audio(Some("nn"), None);
        assert_eq!(
            LOCALES.map(|locale| audio_name(&nynorsk, Some("no"), locale)),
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
    fn names_a_track_without_a_language_after_the_original() {
        let track = audio(None, None);

        assert_eq!(
            audio_name(&track, Some("ja"), Locale::EnUs),
            "Japanese - Original"
        );
        assert_eq!(audio_name(&track, None, Locale::EnUs), "Unknown language");
    }

    #[test]
    fn says_that_a_track_is_a_commentary_or_an_audio_description() {
        let names =
            |track: &AudioTrack| LOCALES.map(|locale| audio_name(track, Some("en"), locale));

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
    fn says_it_between_the_region_and_the_title() {
        let track = commentary(audio(Some("en-GB"), Some("English 5.1")));

        assert_eq!(
            audio_name(&track, Some("en"), Locale::EnUs),
            "English (United Kingdom, Commentary, 5.1)"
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
        assert_eq!(
            text_name(&sdh("fr-CA"), Locale::EnUs),
            "French (Canada, SDH)"
        );
        assert_eq!(
            LOCALES.map(|locale| text_name(&forced("nn"), locale)),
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
