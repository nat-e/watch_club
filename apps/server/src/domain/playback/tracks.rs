//! The Audio Tracks a Media File offers: which one it starts with, and how the master playlist
//! names them in the User's Locale.

use icu_locale::{
    LanguageIdentifier,
    names::{
        DisplayNamesPreferences, LanguageIdentifierDisplayName,
        LanguageIdentifierDisplayNameOptions,
    },
};

use super::store::AudioTrack;
use crate::domain::accounts::preferences::{AudioLanguage, Locale, UserPreferences};

/// Returns the Audio Track a Media File starts with for the User: the one in their Preferred Audio
/// Language, else in the Content's original language, else the file's default. It skips
/// commentaries and audio descriptions unless the file has nothing else.
///
/// A track without a language counts as in the Content's original language, as files often leave
/// out the language of the audio they were made with.
pub(super) fn preferred_audio_track<'a>(
    tracks: &'a [AudioTrack],
    preferences: &UserPreferences,
    original_language: Option<&str>,
) -> Option<&'a AudioTrack> {
    let wanted = match preferences.audio_language {
        AudioLanguage::Original => original_language,
        AudioLanguage::En => Some("en"),
        AudioLanguage::Fr => Some("fr"),
    };

    // A commentary or an audio description only plays when the file holds nothing else
    let dialogue: Vec<&AudioTrack> = tracks
        .iter()
        .filter(|track| !track.is_commentary && !track.is_audio_description)
        .collect();
    let choices = if dialogue.is_empty() {
        tracks.iter().collect()
    } else {
        dialogue
    };

    let in_language = |language: &str| {
        choices
            .iter()
            .find(|track| speaks(track, language, original_language))
            .copied()
    };
    wanted
        .and_then(in_language)
        .or_else(|| original_language.and_then(in_language))
        .or_else(|| choices.iter().find(|track| track.is_default).copied())
        .or_else(|| choices.first().copied())
}

/// Returns whether the Audio Track is in this language, as ISO 639-1 codes compare: a track whose
/// language the file leaves out is in the Content's original language.
fn speaks(track: &AudioTrack, language: &str, original_language: Option<&str>) -> bool {
    match track.language.as_deref() {
        Some(track_language) => base_language(track_language) == base_language(language),
        None => original_language
            .is_some_and(|original| base_language(original) == base_language(language)),
    }
}

/// Returns a language tag without its region or script, such as `fr` for `fr-CA`.
fn base_language(tag: &str) -> &str {
    tag.split(['-', '_']).next().unwrap_or(tag)
}

/// Returns the name of the Audio Track in the Locale, as the Player's audio menu shows it, such as
/// "French (VFQ)": its language, with what its file calls it.
///
/// A track without a language is named after the Content's original language, which it counts as
/// being in.
pub(super) fn audio_track_name(
    track: &AudioTrack,
    locale: Locale,
    original_language: Option<&str>,
) -> String {
    let language = language_name(track.language.as_deref().or(original_language), locale);
    match &track.title {
        Some(title) if !title.trim().is_empty() => format!("{language} ({})", title.trim()),
        _ => language,
    }
}

/// Returns the name of the language in the Locale, such as "Portuguese (Brazil)" or "Portugais
/// (Brésil)", and CLDR's name for an unknown language when a track has none.
///
/// It starts with a capital, as the Phoenix app's names do: French names a language in lower case,
/// where the Player shows it as a label of its own.
fn language_name(language: Option<&str>, locale: Locale) -> String {
    let language_id: LanguageIdentifier = language
        .and_then(|language| language.parse().ok())
        .unwrap_or(LanguageIdentifier::UNKNOWN);
    let preferences = DisplayNamesPreferences::from(&locale_id(locale));
    let options = LanguageIdentifierDisplayNameOptions::default();

    // Its data covers the languages of releases; a rarer one falls back to its tag, such as `sme`
    let name = match LanguageIdentifierDisplayName::try_new_light(preferences, language_id, options)
    {
        Ok(name) => name.as_borrowed().to_string(),
        Err(_) => language.unwrap_or_default().to_owned(),
    };
    capitalized(&name)
}

/// Returns the text with its first letter in upper case, which starts a name in the Player.
fn capitalized(text: &str) -> String {
    let mut characters = text.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().chain(characters).collect(),
        None => String::new(),
    }
}

/// Returns the Locale as a language identifier, which ICU4X names languages in.
fn locale_id(locale: Locale) -> LanguageIdentifier {
    locale
        .language_tag()
        .parse()
        .unwrap_or(LanguageIdentifier::UNKNOWN)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use uuid::Uuid;

    use super::*;
    use crate::domain::playback::stream_path::TrackId;

    fn track(stream_index: i32, language: Option<&str>) -> AudioTrack {
        AudioTrack {
            id: TrackId::new(Uuid::from_u128(u128::try_from(stream_index).unwrap())),
            stream_index,
            language: language.map(ToOwned::to_owned),
            title: None,
            is_default: false,
            is_commentary: false,
            is_audio_description: false,
        }
    }

    fn preferences(audio_language: AudioLanguage) -> UserPreferences {
        UserPreferences {
            locale: Locale::EnUs,
            audio_language,
            subtitle_language: None,
            languages_without_subtitles: BTreeSet::new(),
        }
    }

    #[test]
    fn plays_the_preferred_language() {
        let tracks = [track(1, Some("en")), track(2, Some("fr-CA"))];

        let preferred =
            preferred_audio_track(&tracks, &preferences(AudioLanguage::Fr), Some("en")).unwrap();

        assert_eq!(preferred.stream_index, 2);
    }

    #[test]
    fn falls_back_to_the_original_language() {
        let tracks = [track(1, Some("de")), track(2, Some("en"))];

        let preferred =
            preferred_audio_track(&tracks, &preferences(AudioLanguage::Fr), Some("en")).unwrap();

        assert_eq!(preferred.stream_index, 2);
    }

    #[test]
    fn counts_a_track_without_a_language_as_the_original() {
        let tracks = [track(1, Some("de")), track(2, None)];

        let preferred =
            preferred_audio_track(&tracks, &preferences(AudioLanguage::Original), Some("en"))
                .unwrap();

        assert_eq!(preferred.stream_index, 2);
    }

    #[test]
    fn skips_a_commentary_unless_it_is_all_there_is() {
        let mut commentary = track(1, Some("en"));
        commentary.is_commentary = true;
        let tracks = [commentary, track(2, Some("de"))];

        let preferred =
            preferred_audio_track(&tracks, &preferences(AudioLanguage::En), Some("en")).unwrap();
        assert_eq!(preferred.stream_index, 2);

        let only_commentary = [tracks[0].clone()];
        let preferred = preferred_audio_track(
            &only_commentary,
            &preferences(AudioLanguage::En),
            Some("en"),
        )
        .unwrap();
        assert_eq!(preferred.stream_index, 1);
    }

    #[test]
    fn names_a_track_in_the_locale() {
        let mut french = track(1, Some("fr-CA"));
        let name = |track: &AudioTrack, locale| audio_track_name(track, locale, Some("en"));

        assert_eq!(name(&french, Locale::EnUs), "Canadian French");
        // French names a language in lower case, where the Player shows it as a label of its own
        assert_eq!(name(&french, Locale::FrFr), "Français canadien");

        french.title = Some("VFQ".to_owned());
        assert_eq!(name(&french, Locale::EnUs), "Canadian French (VFQ)");
    }

    #[test]
    fn names_a_track_without_a_language_after_the_original() {
        let track = track(1, None);

        assert_eq!(
            audio_track_name(&track, Locale::EnUs, Some("ja")),
            "Japanese"
        );
        assert_eq!(
            audio_track_name(&track, Locale::EnUs, None),
            "Unknown language",
        );
    }
}
