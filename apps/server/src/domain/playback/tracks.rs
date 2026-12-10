//! The tracks a Media File offers in the Player: its Audio Tracks and its Text Track Choices,
//! which ones it starts with, and how the master playlist names them in the User's Locale.

use icu_locale::{
    LanguageIdentifier,
    names::{
        DisplayNamesPreferences, LanguageIdentifierDisplayName,
        LanguageIdentifierDisplayNameOptions,
    },
};

use super::store::{AudioTrack, TextTrack};
use crate::domain::accounts::preferences::{AudioLanguage, Locale, TrackLanguage, UserPreferences};

/// The codecs of the Text Tracks made of pictures, which come from DVDs and Blu-rays: only OCR
/// could turn them into the WebVTT the Player shows
const PICTURE_CODECS: [&str; 4] = ["hdmv_pgs_subtitle", "dvd_subtitle", "dvb_subtitle", "xsub"];

/// A Text Track a User can pick in the Player, with the name the master playlist gives it.
pub(super) struct TextTrackChoice<'a> {
    pub(super) track: &'a TextTrack,
    /// In the User's Locale, such as "French (Forced)"
    pub(super) name: String,
}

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

/// Returns the language the audio plays in, which the Preferred Text Track follows: the Audio
/// Track's, else the Content's original language, which a track without a language is in.
pub(super) fn audio_track_language<'a>(
    track: Option<&'a AudioTrack>,
    original_language: Option<&'a str>,
) -> Option<&'a str> {
    track
        .and_then(|track| track.language.as_deref())
        .or(original_language)
}

/// Returns the Text Track Choices of a Media File for the User, in the order its subtitle menu
/// shows them: one Text Track per language and region among the Track Languages and the Content's
/// original language, and the Forced Text Track of each.
///
/// A choice is a regular Text Track when its language and region have one, else an SDH Text Track,
/// which also describes sounds. Picture-based Text Tracks are never choices.
pub(super) fn text_track_choices<'a>(
    tracks: &'a [TextTrack],
    locale: Locale,
    original_language: Option<&str>,
) -> Vec<TextTrackChoice<'a>> {
    let offered: Vec<&TextTrack> = tracks
        .iter()
        .filter(|track| is_text(track) && is_offered(track, original_language))
        .collect();

    let mut choices = Vec::new();
    for language in languages_of(&offered) {
        let in_language: Vec<&TextTrack> = offered
            .iter()
            .copied()
            .filter(|track| track.language.as_deref() == Some(language))
            .collect();

        let track_where = |is_wanted: fn(&TextTrack) -> bool| {
            in_language.iter().copied().find(|track| is_wanted(track))
        };
        let regular = track_where(|track| !track.is_forced && !track.is_sdh);
        let sdh = track_where(|track| !track.is_forced && track.is_sdh);
        let forced = track_where(|track| track.is_forced);

        // A regular Text Track reads better than an SDH one, which also describes sounds
        for track in regular.or(sdh).into_iter().chain(forced) {
            choices.push(TextTrackChoice {
                track,
                name: text_track_name(track, locale),
            });
        }
    }

    choices.sort_by(|choice, other| choice.name.cmp(&other.name));
    choices
}

/// Returns the Text Track a Media File starts with for the User: the choice in their Preferred
/// Subtitle Language, unless the audio is in one of their Languages Without Subtitles.
///
/// Otherwise, the Forced Text Track in their Preferred Subtitle Language, else the one in the
/// audio's language, else none: forced subtitles translate what the audio's language doesn't
/// cover, so they play even for a User who asked for no subtitles.
pub(super) fn preferred_text_track<'a>(
    choices: &'a [TextTrackChoice<'a>],
    preferences: &UserPreferences,
    audio_language: Option<&str>,
) -> Option<&'a TextTrackChoice<'a>> {
    let wanted = preferences.subtitle_language.map(TrackLanguage::code);
    let watches_without_subtitles = preferences
        .languages_without_subtitles
        .iter()
        .any(|language| audio_language.is_some_and(|audio| same_language(audio, language.code())));

    let in_language = |language: &str, forced: bool| {
        choices
            .iter()
            .find(|choice| choice.track.is_forced == forced && reads(choice.track, language))
    };
    if let Some(wanted) = wanted
        && !watches_without_subtitles
        && let Some(choice) = in_language(wanted, false)
    {
        return Some(choice);
    }

    wanted
        .and_then(|wanted| in_language(wanted, true))
        .or_else(|| audio_language.and_then(|audio| in_language(audio, true)))
}

/// Returns whether the Player can show the Text Track: its subtitles are text, not pictures.
pub(super) fn is_text(track: &TextTrack) -> bool {
    !PICTURE_CODECS.contains(&track.codec.as_str())
}

/// Returns whether the Text Track is in a language the Player offers: a Track Language, or the
/// Content's original language. A track whose language the file leaves out is in none of them, as
/// nothing says which one it reads.
fn is_offered(track: &TextTrack, original_language: Option<&str>) -> bool {
    let Some(language) = track.language.as_deref() else {
        return false;
    };
    TrackLanguage::ALL
        .iter()
        .map(|offered| offered.code())
        .chain(original_language)
        .any(|offered| same_language(language, offered))
}

/// Returns the languages of the Text Tracks, with their regions, each once, in the file's order.
fn languages_of<'a>(tracks: &[&'a TextTrack]) -> Vec<&'a str> {
    let mut languages: Vec<&str> = Vec::new();
    for language in tracks.iter().filter_map(|track| track.language.as_deref()) {
        if !languages.contains(&language) {
            languages.push(language);
        }
    }
    languages
}

/// Returns whether the Text Track reads in this language, as ISO 639-1 codes compare.
fn reads(track: &TextTrack, language: &str) -> bool {
    track
        .language
        .as_deref()
        .is_some_and(|track_language| same_language(track_language, language))
}

/// Returns whether the two language tags are the same language, whatever their regions, such as
/// `fr-CA` and `fr`.
fn same_language(tag: &str, other: &str) -> bool {
    base_language(tag) == base_language(other)
}

/// Returns the name of the Text Track Choice in the Locale, as the Player's subtitle menu shows
/// it, such as "French (Forced)" or "English (SDH)": its language, and what it adds to it.
fn text_track_name(track: &TextTrack, locale: Locale) -> String {
    let language = language_name(track.language.as_deref(), locale);
    if track.is_forced {
        return format!("{language} ({})", forced_name(locale));
    }
    if track.is_sdh {
        return format!("{language} ({})", sdh_name(locale));
    }
    language
}

/// Returns what the Player calls a Forced Text Track in the Locale, which only translates what the
/// audio's language doesn't cover.
const fn forced_name(locale: Locale) -> &'static str {
    match locale {
        Locale::EnUs => "Forced",
        Locale::FrFr => "forcés",
    }
}

/// Returns what the Player calls an SDH Text Track in the Locale, which also describes sounds for
/// deaf and hard of hearing viewers.
const fn sdh_name(locale: Locale) -> &'static str {
    match locale {
        Locale::EnUs => "SDH",
        Locale::FrFr => "SME",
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
    use std::{collections::BTreeSet, path::PathBuf};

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

    /// A Text Track of the video, in this language, with the name its tests go by.
    fn text_track(stream_index: i32, language: &str) -> TextTrack {
        TextTrack {
            id: TrackId::new(Uuid::from_u128(u128::try_from(stream_index).unwrap())),
            path: PathBuf::from("/movies/film.mkv"),
            stream_index,
            codec: "subrip".to_owned(),
            language: Some(language.to_owned()),
            is_forced: false,
            is_sdh: false,
        }
    }

    fn forced(stream_index: i32, language: &str) -> TextTrack {
        TextTrack {
            is_forced: true,
            ..text_track(stream_index, language)
        }
    }

    fn sdh(stream_index: i32, language: &str) -> TextTrack {
        TextTrack {
            is_sdh: true,
            ..text_track(stream_index, language)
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

    /// The preferences of a User who wants subtitles in this language, and none when the audio is
    /// already in one of these.
    fn subtitle_preferences(
        subtitle_language: Option<TrackLanguage>,
        without_subtitles: &[TrackLanguage],
    ) -> UserPreferences {
        UserPreferences {
            subtitle_language,
            languages_without_subtitles: without_subtitles.iter().copied().collect(),
            ..preferences(AudioLanguage::Original)
        }
    }

    /// The names of the choices, in the order the Player's subtitle menu shows them.
    fn names(choices: &[TextTrackChoice<'_>]) -> Vec<String> {
        choices.iter().map(|choice| choice.name.clone()).collect()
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

    #[test]
    fn offers_one_choice_per_language_and_region() {
        // A Spanish track is in none of the languages the Player offers
        let tracks = [
            text_track(1, "en"),
            text_track(2, "fr"),
            text_track(3, "fr-CA"),
            text_track(4, "es"),
        ];

        let choices = text_track_choices(&tracks, Locale::EnUs, Some("en"));

        assert_eq!(names(&choices), ["Canadian French", "English", "French"]);
    }

    #[test]
    fn offers_the_contents_original_language() {
        let tracks = [text_track(1, "ja"), text_track(2, "de")];

        let choices = text_track_choices(&tracks, Locale::EnUs, Some("ja"));

        assert_eq!(names(&choices), ["Japanese"]);
    }

    #[test]
    fn offers_an_sdh_track_when_its_language_has_no_other() {
        let tracks = [sdh(1, "en"), sdh(2, "fr"), text_track(3, "fr")];

        let choices = text_track_choices(&tracks, Locale::EnUs, Some("en"));

        assert_eq!(names(&choices), ["English (SDH)", "French"]);
    }

    #[test]
    fn offers_a_forced_track_beside_its_language() {
        let tracks = [text_track(1, "en"), forced(2, "fr")];

        let choices = text_track_choices(&tracks, Locale::EnUs, Some("en"));

        assert_eq!(names(&choices), ["English", "French (Forced)"]);
        assert_eq!(
            names(&text_track_choices(&tracks, Locale::FrFr, Some("en"))),
            ["Anglais", "Fran\u{e7}ais (forc\u{e9}s)"],
        );
    }

    #[test]
    fn never_offers_picture_subtitles() {
        let pictures = TextTrack {
            codec: "hdmv_pgs_subtitle".to_owned(),
            ..text_track(1, "en")
        };
        let tracks = [pictures, text_track(2, "fr")];

        let choices = text_track_choices(&tracks, Locale::EnUs, Some("en"));

        assert_eq!(names(&choices), ["French"]);
    }

    #[test]
    fn never_offers_a_track_without_a_language() {
        let tracks = [TextTrack {
            language: None,
            ..text_track(1, "en")
        }];

        let choices = text_track_choices(&tracks, Locale::EnUs, Some("en"));

        assert!(choices.is_empty());
    }

    #[test]
    fn starts_with_the_preferred_subtitle_language() {
        let tracks = [text_track(1, "en"), text_track(2, "fr")];
        let choices = text_track_choices(&tracks, Locale::EnUs, Some("en"));
        let preferences = subtitle_preferences(Some(TrackLanguage::Fr), &[TrackLanguage::Fr]);

        let preferred = preferred_text_track(&choices, &preferences, Some("en")).unwrap();

        assert_eq!(preferred.name, "French");
    }

    #[test]
    fn starts_with_the_forced_track_when_the_audio_needs_no_subtitles() {
        // A User who wants French subtitles, but none for French audio, playing a French film
        let tracks = [text_track(1, "fr"), forced(2, "fr")];
        let choices = text_track_choices(&tracks, Locale::EnUs, Some("fr"));
        let preferences = subtitle_preferences(Some(TrackLanguage::Fr), &[TrackLanguage::Fr]);

        let preferred = preferred_text_track(&choices, &preferences, Some("fr")).unwrap();

        assert_eq!(preferred.name, "French (Forced)");
    }

    #[test]
    fn starts_with_the_forced_track_in_the_audios_language_without_a_preference() {
        let tracks = [forced(1, "en"), text_track(2, "fr")];
        let choices = text_track_choices(&tracks, Locale::EnUs, Some("en"));
        let preferences = subtitle_preferences(None, &[]);

        let preferred = preferred_text_track(&choices, &preferences, Some("en")).unwrap();

        assert_eq!(preferred.name, "English (Forced)");
    }

    #[test]
    fn starts_without_subtitles_when_no_choice_matches() {
        let tracks = [text_track(1, "en")];
        let choices = text_track_choices(&tracks, Locale::EnUs, Some("en"));
        let preferences = subtitle_preferences(Some(TrackLanguage::Fr), &[]);

        assert!(preferred_text_track(&choices, &preferences, Some("en")).is_none());
    }
}
