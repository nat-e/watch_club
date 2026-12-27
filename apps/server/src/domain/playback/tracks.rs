//! The tracks a Media File offers in the Player: its Audio Tracks and its Text Track Choices,
//! which ones it starts with, and how the master playlist names them in the User's Locale.

use std::collections::{HashMap, HashSet};

use icu_locale::{
    LanguageIdentifier,
    names::{
        DisplayNamesPreferences, LanguageIdentifierDisplayName,
        LanguageIdentifierDisplayNameOptions,
    },
    subtags::Region,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::domain::{
    accounts::preferences::{Locale, TrackLanguage, UserPreferences},
    library::{
        media_files::{SavedAudioTrack, SavedTextTrack, SavedVideo},
        tracks::{
            AudioTrack, TextTrack, TrackId,
            languages::{filter_by_language, same_language},
        },
    },
};

/// The codecs of the Text Tracks made of pictures, which come from DVDs and Blu-rays: only OCR
/// could turn them into the WebVTT the Player shows
const PICTURE_CODECS: [&str; 4] = ["hdmv_pgs_subtitle", "dvd_subtitle", "dvb_subtitle", "xsub"];

/// What the Player plays of a Media File for the User: the tracks of its audio and subtitle menus, in
/// the order those menus show them, and its forced subtitles, which no menu shows.
pub(super) struct PlayerTracks {
    /// Every Audio Track, in the file's order
    pub(super) audio: Vec<PlayerAudioTrack>,
    /// Its Text Track Choices, by name
    pub(super) subtitles: Vec<PlayerTrack>,
    /// The Forced Text Tracks that show while subtitles are off
    pub(super) forced_subtitles: Vec<PlayerTrack>,
}

/// An Audio Track as the Player offers it.
pub(super) struct PlayerAudioTrack {
    pub(super) track: PlayerTrack,
    /// The one of `PlayerTracks::forced_subtitles` that shows with it while subtitles are off
    pub(super) forced_text_track_id: Option<TrackId>,
}

/// A track of the Player, as the master playlist lists it.
pub(super) struct PlayerTrack {
    pub(super) id: TrackId,
    /// Its name in the User's Locale, such as "English (SDH)". No other track of its kind has it, and
    /// the master playlist can write it as it is
    pub(super) name: String,
    /// Its language as a BCP 47 tag, such as `pt-BR`, or none when nothing tells it
    pub(super) language: Option<String>,
}

/// The tracks a Media File plays, or starts with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct PlayingTracks {
    /// Null for a video without sound, or when its player can't tell
    #[schema(required = true)]
    pub audio_track_id: Option<TrackId>,
    /// One of its Text Track Choices, or null when subtitles are off, even while a Forced Text Track
    /// shows. An older app can send that one's ID, which reads as off
    #[schema(required = true)]
    pub text_track_id: Option<TrackId>,
}

/// Returns what the Player offers the User for the Media File: its Audio Tracks, in the file's
/// order, and its Text Track Choices, in alphabetical order, each named in the User's Locale. It also
/// returns the Forced Text Track that goes with each Audio Track.
pub(super) fn player_tracks(video: &SavedVideo, preferences: &UserPreferences) -> PlayerTracks {
    let original_language = video.original_language.as_deref();

    let mut audio: Vec<PlayerTrack> = video
        .audio_tracks
        .iter()
        .map(|track| PlayerTrack {
            id: track.id,
            name: audio_track_name(&track.track, preferences.locale, original_language),
            // Players that pick the forced subtitles by themselves need the language it counts as
            language: audio_track_language(Some(&track.track), original_language)
                .map(ToOwned::to_owned),
        })
        .collect();
    number_repeated_names(&mut audio);

    let named_text_track = |saved: &SavedTextTrack| PlayerTrack {
        id: saved.id,
        name: text_track_name(&saved.track, preferences.locale),
        language: saved.track.language.clone(),
    };
    let mut subtitles: Vec<PlayerTrack> =
        text_track_choices(&video.text_tracks, original_language, preferences)
            .into_iter()
            .map(named_text_track)
            .collect();
    subtitles.sort_by(|track, other| track.name.cmp(&other.name));
    number_repeated_names(&mut subtitles);

    let forced_by_audio: Vec<Option<&SavedTextTrack>> = video
        .audio_tracks
        .iter()
        .map(|saved| forced_text_track(video, &saved.track, preferences.locale))
        .collect();
    // Several Audio Tracks can share one
    let mut forced_ids: HashSet<TrackId> = HashSet::new();
    let mut forced_subtitles: Vec<PlayerTrack> = forced_by_audio
        .iter()
        .flatten()
        .filter(|forced| forced_ids.insert(forced.id))
        .map(|&forced| named_text_track(forced))
        .collect();
    number_repeated_names(&mut forced_subtitles);

    PlayerTracks {
        audio: audio
            .into_iter()
            .zip(forced_by_audio)
            .map(|(track, forced)| PlayerAudioTrack {
                track,
                forced_text_track_id: forced.map(|forced| forced.id),
            })
            .collect(),
        subtitles,
        forced_subtitles,
    }
}

/// Returns the Forced Text Track that shows with the Audio Track while subtitles are off: the one in
/// its language that the Player can stream. Of several regions, it's the audio's, else the User's.
fn forced_text_track<'a>(
    video: &'a SavedVideo,
    audio: &AudioTrack,
    locale: Locale,
) -> Option<&'a SavedTextTrack> {
    let original_language = video.original_language.as_deref();
    let language = audio_track_language(Some(audio), original_language)?;
    let forced = video
        .text_tracks
        .iter()
        .filter(|saved| saved.track.is_forced && is_streamable(&saved.track, original_language))
        .collect();
    let forced = text_tracks_in(forced, language);

    forced
        .iter()
        .find(|saved| saved.track.language.as_deref() == Some(language))
        .copied()
        .or_else(|| in_the_users_region(&forced, locale))
}

/// Numbers the tracks of a menu that share a name, such as "English" then "English 2". HLS asks for
/// names of their own, and Google's player on TVs merges the tracks that share one.
fn number_repeated_names(tracks: &mut [PlayerTrack]) {
    let mut names_taken: HashSet<String> = HashSet::new();
    for track in tracks {
        let mut name = track.name.clone();
        let mut number = 1;
        while !names_taken.insert(name.clone()) {
            number += 1;
            name = format!("{} {number}", track.name);
        }
        track.name = name;
    }
}

/// Returns the tracks the Media File starts with for the User: its Preferred Audio Track and its
/// Preferred Text Track.
pub(super) fn preferred_tracks(video: &SavedVideo, preferences: &UserPreferences) -> PlayingTracks {
    let original_language = video.original_language.as_deref();
    let audio = preferred_audio_track(&video.audio_tracks, preferences, original_language);
    let text = preferred_text_track(
        &text_track_choices(&video.text_tracks, original_language, preferences),
        preferences,
        audio_track_language(audio.map(|audio| &audio.track), original_language),
    );

    PlayingTracks {
        audio_track_id: audio.map(|audio| audio.id),
        text_track_id: text.map(|text| text.id),
    }
}

/// Returns the tracks the Media File starts with after another one of its Content: in the languages
/// that one played, or with subtitles off as it had them. The User's preferred tracks replace those
/// it lacks.
pub(super) fn tracks_after(
    last_video: &SavedVideo,
    last_tracks: PlayingTracks,
    video: &SavedVideo,
    preferences: &UserPreferences,
) -> PlayingTracks {
    let original_language = video.original_language.as_deref();

    let audio = last_video
        .audio_tracks
        .iter()
        .find(|saved| Some(saved.id) == last_tracks.audio_track_id)
        .and_then(|last| audio_track_like(&last.track, &video.audio_tracks, original_language))
        .or_else(|| preferred_audio_track(&video.audio_tracks, preferences, original_language));

    let choices = text_track_choices(&video.text_tracks, original_language, preferences);
    let text = last_tracks.text_track_id.and_then(|last_text_track_id| {
        let last = last_video
            .text_tracks
            .iter()
            .find(|saved| saved.id == last_text_track_id);
        // Subtitles were off, for an older app that says which ones showed meanwhile
        if last.is_some_and(|last| last.track.is_forced) {
            return None;
        }

        last.and_then(|last| text_track_like(&last.track, &choices))
            .or_else(|| {
                let audio_language =
                    audio_track_language(audio.map(|audio| &audio.track), original_language);
                preferred_text_track(&choices, preferences, audio_language)
            })
    });

    PlayingTracks {
        audio_track_id: audio.map(|audio| audio.id),
        text_track_id: text.map(|text| text.id),
    }
}

/// Returns the Audio Track in the same language as this one of another file, in the same region
/// when there's one, such as Canadian French.
fn audio_track_like<'a>(
    last: &AudioTrack,
    tracks: &'a [SavedAudioTrack],
    original_language: Option<&'a str>,
) -> Option<&'a SavedAudioTrack> {
    let language = audio_track_language(Some(last), original_language)?;
    let choices = dialogue_tracks_in(tracks, language, original_language);

    let in_the_region = choices
        .iter()
        .find(|saved| saved.track.language.as_deref() == Some(language));
    in_the_region.or(choices.first()).copied()
}

/// Returns the Text Track Choice in the same language as this one of another file, in the same region
/// when there's one.
fn text_track_like<'a>(
    last: &TextTrack,
    choices: &[&'a SavedTextTrack],
) -> Option<&'a SavedTextTrack> {
    let language = last.language.as_deref()?;
    let choices = text_tracks_in(choices.to_vec(), language);

    let in_the_region = choices
        .iter()
        .find(|saved| saved.track.language.as_deref() == Some(language));
    in_the_region.or(choices.first()).copied()
}

/// Returns the Audio Track a Media File starts with for the User: the one in their Preferred Audio
/// Language, else its original Audio Track. It skips commentaries and audio descriptions unless the
/// file has nothing else.
fn preferred_audio_track<'a>(
    tracks: &'a [SavedAudioTrack],
    preferences: &UserPreferences,
    original_language: Option<&'a str>,
) -> Option<&'a SavedAudioTrack> {
    preferences
        .audio_language
        .track_language()
        .and_then(|wanted| {
            dialogue_tracks_in(tracks, wanted.code(), original_language)
                .first()
                .copied()
        })
        .or_else(|| original_audio_track(tracks, original_language))
}

/// Returns the Audio Track of a Media File that is the same for every viewer: the one in the
/// Content's original language, else the file's default, else its first. It skips commentaries and
/// audio descriptions unless the file has nothing else.
pub(super) fn original_audio_track<'a>(
    tracks: &'a [SavedAudioTrack],
    original_language: Option<&'a str>,
) -> Option<&'a SavedAudioTrack> {
    let choices = dialogue_tracks(tracks);
    original_language
        .and_then(|language| {
            dialogue_tracks_in(tracks, language, original_language)
                .first()
                .copied()
        })
        .or_else(|| choices.iter().find(|saved| saved.track.is_default).copied())
        .or_else(|| choices.first().copied())
}

/// Returns the Audio Tracks a Media File can start with in this language, in the file's order.
///
/// A track without a language counts as in the Content's original language, as files often leave
/// out the language of the audio they were made with.
fn dialogue_tracks_in<'a>(
    tracks: &'a [SavedAudioTrack],
    language: &str,
    original_language: Option<&'a str>,
) -> Vec<&'a SavedAudioTrack> {
    filter_by_language(dialogue_tracks(tracks), language, |saved| {
        audio_track_language(Some(&saved.track), original_language)
    })
}

/// Returns the Audio Tracks a Media File can start with: a commentary or an audio description only
/// when it holds nothing else.
fn dialogue_tracks(tracks: &[SavedAudioTrack]) -> Vec<&SavedAudioTrack> {
    let dialogue: Vec<&SavedAudioTrack> = tracks
        .iter()
        .filter(|saved| !saved.track.is_commentary && !saved.track.is_audio_description)
        .collect();
    if dialogue.is_empty() {
        tracks.iter().collect()
    } else {
        dialogue
    }
}

/// Returns the language the audio plays in, which the Preferred Text Track follows: the Audio
/// Track's, else the Content's original language, which a track without a language is in.
fn audio_track_language<'a>(
    track: Option<&'a AudioTrack>,
    original_language: Option<&'a str>,
) -> Option<&'a str> {
    track
        .and_then(|track| track.language.as_deref())
        .or(original_language)
}

/// Returns the Text Track Choices among the Media File's Text Tracks, in the file's order: one
/// Text Track per language and region among the Track Languages and the Content's original
/// language. A Forced Text Track is never one.
///
/// A choice is a regular Text Track when its language and region have one, else an SDH Text Track,
/// which also describes sounds, and the other way around for a User with Prefer SDH.
fn text_track_choices<'a>(
    tracks: &'a [SavedTextTrack],
    original_language: Option<&str>,
    preferences: &UserPreferences,
) -> Vec<&'a SavedTextTrack> {
    let offered: Vec<&SavedTextTrack> = tracks
        .iter()
        .filter(|saved| !saved.track.is_forced && is_streamable(&saved.track, original_language))
        .collect();

    let mut chosen = Vec::new();
    for language in languages_of(&offered) {
        let track_where = |is_wanted: fn(&TextTrack) -> bool| {
            offered.iter().copied().find(|saved| {
                saved.track.language.as_deref() == Some(language) && is_wanted(&saved.track)
            })
        };
        let regular = track_where(|track| !track.is_sdh);
        let sdh = track_where(|track| track.is_sdh);

        let choice = if preferences.prefers_sdh {
            sdh.or(regular)
        } else {
            regular.or(sdh)
        };
        chosen.extend(choice.map(|saved| saved.id));
    }

    tracks
        .iter()
        .filter(|saved| chosen.contains(&saved.id))
        .collect()
}

/// Returns the Text Track with this ID when the Player can stream it: its subtitles are text, in a
/// language the Player offers. It may be the Text Track Choice of other Users only.
pub(super) fn find_streamable_text_track(
    video: &SavedVideo,
    track_id: TrackId,
) -> Option<&SavedTextTrack> {
    let original_language = video.original_language.as_deref();
    video
        .text_tracks
        .iter()
        .find(|saved| saved.id == track_id && is_streamable(&saved.track, original_language))
}

/// Returns, for each Text Track of the video that the Player can stream, the Text Track Choice that
/// shows in its place: itself when it's one, else the one in the exact same language and region. A
/// Forced Text Track has none.
pub(super) fn text_track_choice_by_track(
    video: &SavedVideo,
    preferences: &UserPreferences,
) -> HashMap<TrackId, TrackId> {
    let original_language = video.original_language.as_deref();
    let choices = text_track_choices(&video.text_tracks, original_language, preferences);

    video
        .text_tracks
        .iter()
        .filter(|saved| !saved.track.is_forced && is_streamable(&saved.track, original_language))
        .filter_map(|saved| {
            let choice = choices
                .iter()
                .find(|choice| choice.track.language == saved.track.language)?;
            Some((saved.id, choice.id))
        })
        .collect()
}

/// Returns the Text Track a Media File starts with for the User: the Text Track Choice in their
/// Preferred Subtitle Language, unless the audio is in one of their Languages Without Subtitles.
/// Otherwise, subtitles are off.
fn preferred_text_track<'a>(
    choices: &[&'a SavedTextTrack],
    preferences: &UserPreferences,
    audio_language: Option<&str>,
) -> Option<&'a SavedTextTrack> {
    let wanted = preferences.subtitle_language?.code();
    let watches_without_subtitles = audio_language.is_some_and(|audio| {
        preferences
            .languages_without_subtitles
            .iter()
            .any(|language| same_language(audio, language.code()))
    });
    if watches_without_subtitles {
        return None;
    }

    in_the_users_region(
        &text_tracks_in(choices.to_vec(), wanted),
        preferences.locale,
    )
}

/// Returns the Text Track that suits the User best among those reading the same language, such as
/// French and Canadian French: the one in the region of the User's Locale, else the one without a
/// region, else the first.
fn in_the_users_region<'a>(
    tracks: &[&'a SavedTextTrack],
    locale: Locale,
) -> Option<&'a SavedTextTrack> {
    let in_the_region = tracks.iter().find(|saved| {
        saved
            .track
            .language
            .as_deref()
            .and_then(region_of)
            .is_some_and(|region| region.as_str() == locale.country())
    });
    let without_a_region = tracks.iter().find(|saved| {
        saved
            .track
            .language
            .as_deref()
            .and_then(region_of)
            .is_none()
    });

    in_the_region
        .or(without_a_region)
        .or(tracks.first())
        .copied()
}

/// Returns the region of a language tag, such as `CA` for `fr-CA`, or None when it names none, as
/// `fr` and `zh-Hans` do.
fn region_of(tag: &str) -> Option<Region> {
    tag.parse::<LanguageIdentifier>()
        .ok()
        .and_then(|tag| tag.region)
}

/// Returns the IDs of the video's Forced Text Tracks that the Player can stream, for any User.
pub(super) fn forced_text_track_ids(video: &SavedVideo) -> HashSet<TrackId> {
    let original_language = video.original_language.as_deref();
    video
        .text_tracks
        .iter()
        .filter(|saved| saved.track.is_forced && is_streamable(&saved.track, original_language))
        .map(|saved| saved.id)
        .collect()
}

/// Returns whether the Player can stream the Text Track: its subtitles are text, in a language the
/// Player offers. The Text Track Choices of every User are among these.
fn is_streamable(track: &TextTrack, original_language: Option<&str>) -> bool {
    is_text(track) && is_offered(track, original_language)
}

/// Returns whether the Player can show the Text Track: its subtitles are text, not pictures.
fn is_text(track: &TextTrack) -> bool {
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

/// Returns the languages of the Text Tracks, with their regions, each once, in the file's order,
/// such as `fr` and `fr-CA`.
fn languages_of<'a>(tracks: &[&'a SavedTextTrack]) -> Vec<&'a str> {
    let mut languages: Vec<&str> = Vec::new();
    for language in tracks
        .iter()
        .filter_map(|saved| saved.track.language.as_deref())
    {
        if !languages.contains(&language) {
            languages.push(language);
        }
    }
    languages
}

/// Returns the Text Tracks in this language, whatever their regions, in their order.
fn text_tracks_in<'a>(tracks: Vec<&'a SavedTextTrack>, language: &str) -> Vec<&'a SavedTextTrack> {
    filter_by_language(tracks, language, |saved| saved.track.language.as_deref())
}

/// Returns the name of the Text Track in the Locale, such as "English (SDH)" or "French (forced)":
/// its language, and what it adds to it. A Problem Report also says it.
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
        Locale::EnUs => "forced",
        Locale::FrFr => "forcés",
        Locale::PlPl => "wymuszone",
    }
}

/// Returns what the Player calls an SDH Text Track in the Locale, which also describes sounds for
/// deaf and hard of hearing viewers.
const fn sdh_name(locale: Locale) -> &'static str {
    match locale {
        Locale::EnUs => "SDH",
        Locale::FrFr => "SME",
        Locale::PlPl => "dla niesłyszących",
    }
}

/// Returns the name of the Audio Track in the Locale, as the Player's audio menu shows it, such as
/// "French (VFQ)": its language, with what its file calls it.
///
/// A track without a language is named after the Content's original language, which it counts as
/// being in. The name leaves out the quotes and line breaks of the file's, which HLS can't write.
fn audio_track_name(track: &AudioTrack, locale: Locale, original_language: Option<&str>) -> String {
    let language = language_name(track.language.as_deref().or(original_language), locale);
    let title = track
        .title
        .as_deref()
        .unwrap_or_default()
        .replace(['"', '\r', '\n'], "");
    match title.trim() {
        "" => language,
        title => format!("{language} ({title})"),
    }
}

/// Returns the name of the language in the Locale, such as "Portuguese (Brazil)" or "Portugais
/// (Brésil)", and CLDR's name for an unknown language when a track has none.
///
/// It starts with a capital: French and Polish name a language in lower case, where the Player shows it as a label of its own.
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
    use std::{collections::BTreeSet, path::PathBuf, time::Duration};

    use jiff::Timestamp;
    use uuid::Uuid;

    use super::*;
    use crate::domain::{
        accounts::preferences::AudioLanguage,
        library::{
            media_files::{MediaFileId, SavedVideoTrack, VideoVersion},
            tracks::{Keyframe, TrackId, VideoTrack},
        },
    };

    fn track(stream_index: i32, language: Option<&str>) -> SavedAudioTrack {
        SavedAudioTrack {
            id: TrackId::new(Uuid::from_u128(u128::try_from(stream_index).unwrap())),
            track: AudioTrack {
                stream_index,
                codec: "aac".to_owned(),
                language: language.map(ToOwned::to_owned),
                title: None,
                channels: Some(2),
                is_default: false,
                is_commentary: false,
                is_audio_description: false,
            },
        }
    }

    /// A Text Track of the video, in this language, with the name its tests go by.
    fn text_track(stream_index: i32, language: &str) -> SavedTextTrack {
        SavedTextTrack {
            id: TrackId::new(Uuid::from_u128(u128::try_from(stream_index).unwrap())),
            path: PathBuf::from("/movies/film.mkv"),
            track: TextTrack {
                stream_index,
                codec: "subrip".to_owned(),
                language: Some(language.to_owned()),
                title: None,
                is_default: false,
                is_forced: false,
                is_sdh: false,
            },
        }
    }

    fn forced(stream_index: i32, language: &str) -> SavedTextTrack {
        let mut saved = text_track(stream_index, language);
        saved.track.is_forced = true;
        saved
    }

    fn sdh(stream_index: i32, language: &str) -> SavedTextTrack {
        let mut saved = text_track(stream_index, language);
        saved.track.is_sdh = true;
        saved
    }

    fn preferences(audio_language: AudioLanguage) -> UserPreferences {
        UserPreferences {
            locale: Locale::EnUs,
            audio_language,
            subtitle_language: None,
            languages_without_subtitles: BTreeSet::new(),
            prefers_sdh: false,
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

    /// The same preferences, of a User who has Prefer SDH.
    fn prefers_sdh(preferences: UserPreferences) -> UserPreferences {
        UserPreferences {
            prefers_sdh: true,
            ..preferences
        }
    }

    /// A Media File's video with these Text Tracks, playing a Content made in this language, which
    /// its one Audio Track is in.
    fn video(text_tracks: Vec<SavedTextTrack>, original_language: &str) -> SavedVideo {
        SavedVideo {
            version: VideoVersion {
                media_file_id: MediaFileId::from_bytes([0; 16]),
                size: 1_000_000,
                modified_at: Timestamp::UNIX_EPOCH,
            },
            path: PathBuf::from("/movies/film.mkv"),
            duration: Duration::from_secs(120),
            bit_rate: 1_000_000,
            keyframes: vec![Keyframe {
                time: Duration::ZERO,
                bytes: 15_000_000,
            }],
            video_track: SavedVideoTrack {
                id: TrackId::new(Uuid::from_u128(0)),
                track: VideoTrack {
                    stream_index: 0,
                    codec: "h264".to_owned(),
                    profile: None,
                    level: None,
                    width: 1920,
                    height: 1080,
                    frame_rate: None,
                    bit_rate: None,
                    bit_depth: Some(8),
                    hdr_format: None,
                    is_default: true,
                },
            },
            audio_tracks: vec![track(1, Some(original_language))],
            text_tracks,
            content_id: None,
            original_language: Some(original_language.to_owned()),
        }
    }

    /// The names of the subtitles the Player's menu offers, in the order it shows them.
    fn subtitle_names(video: &SavedVideo, preferences: &UserPreferences) -> Vec<String> {
        player_tracks(video, preferences)
            .subtitles
            .into_iter()
            .map(|track| track.name)
            .collect()
    }

    /// The name of the forced subtitles that show with each Audio Track while subtitles are off.
    fn forced_names(video: &SavedVideo, preferences: &UserPreferences) -> Vec<Option<String>> {
        let tracks = player_tracks(video, preferences);
        tracks
            .audio
            .iter()
            .map(|audio| {
                let forced_id = audio.forced_text_track_id?;
                let forced = tracks
                    .forced_subtitles
                    .iter()
                    .find(|track| track.id == forced_id)?;
                Some(forced.name.clone())
            })
            .collect()
    }

    /// The name of the subtitles the Media File starts with, or None when it starts with none.
    fn default_subtitles(video: &SavedVideo, preferences: &UserPreferences) -> Option<String> {
        let default_id = preferred_tracks(video, preferences).text_track_id?;
        player_tracks(video, preferences)
            .subtitles
            .into_iter()
            .find(|track| track.id == default_id)
            .map(|track| track.name)
    }

    #[test]
    fn plays_the_preferred_language() {
        let tracks = [track(1, Some("en")), track(2, Some("fr-CA"))];

        let preferred =
            preferred_audio_track(&tracks, &preferences(AudioLanguage::Fr), Some("en")).unwrap();

        assert_eq!(preferred.track.stream_index, 2);
    }

    #[test]
    fn falls_back_to_the_original_language() {
        let tracks = [track(1, Some("de")), track(2, Some("en"))];

        let preferred =
            preferred_audio_track(&tracks, &preferences(AudioLanguage::Fr), Some("en")).unwrap();

        assert_eq!(preferred.track.stream_index, 2);
    }

    #[test]
    fn starts_a_norwegian_film_on_its_norwegian_audio() {
        let original = |languages: &[&str], original_language| {
            let tracks: Vec<SavedAudioTrack> = (1..)
                .zip(languages)
                .map(|(stream_index, language)| track(stream_index, Some(language)))
                .collect();
            preferred_audio_track(
                &tracks,
                &preferences(AudioLanguage::Original),
                Some(original_language),
            )
            .and_then(|saved| saved.track.language.clone())
            .unwrap()
        };

        assert_eq!(original(&["fr", "nb"], "no"), "nb");
        assert_eq!(original(&["fr", "nn"], "no"), "nn");
        assert_eq!(original(&["fr", "no"], "nb"), "no");
        // The one it was made in first
        assert_eq!(original(&["nb", "nn-NO"], "nn"), "nn-NO");
    }

    #[test]
    fn counts_a_track_without_a_language_as_the_original() {
        let tracks = [track(1, Some("de")), track(2, None)];

        let preferred =
            preferred_audio_track(&tracks, &preferences(AudioLanguage::Original), Some("en"))
                .unwrap();

        assert_eq!(preferred.track.stream_index, 2);
    }

    #[test]
    fn skips_a_commentary_unless_it_is_all_there_is() {
        let mut commentary = track(1, Some("en"));
        commentary.track.is_commentary = true;
        let tracks = [commentary, track(2, Some("de"))];

        let preferred =
            preferred_audio_track(&tracks, &preferences(AudioLanguage::En), Some("en")).unwrap();
        assert_eq!(preferred.track.stream_index, 2);

        let only_commentary = [tracks[0].clone()];
        let preferred = preferred_audio_track(
            &only_commentary,
            &preferences(AudioLanguage::En),
            Some("en"),
        )
        .unwrap();
        assert_eq!(preferred.track.stream_index, 1);
    }

    #[test]
    fn takes_the_original_audio_track_whoever_watches() {
        let default = |mut saved: SavedAudioTrack| {
            saved.track.is_default = true;
            saved
        };
        let commentary = |mut saved: SavedAudioTrack| {
            saved.track.is_commentary = true;
            saved
        };
        let stream_index = |tracks: &[SavedAudioTrack], original_language| {
            original_audio_track(tracks, original_language).map(|saved| saved.track.stream_index)
        };
        let dubbed = [default(track(1, Some("fr"))), track(2, Some("en-US"))];

        assert_eq!(stream_index(&dubbed, Some("en")), Some(2));
        // In neither: the default
        assert_eq!(stream_index(&dubbed, Some("ja")), Some(1));
        assert_eq!(stream_index(&dubbed, None), Some(1));
        let commented = [
            commentary(default(track(1, Some("en")))),
            track(2, Some("fr")),
        ];
        assert_eq!(stream_index(&commented, Some("en")), Some(2));
        assert_eq!(stream_index(&commented[..1], Some("en")), Some(1));
        assert_eq!(stream_index(&[], Some("en")), None);
    }

    #[test]
    fn names_a_track_in_the_locale() {
        let mut french = track(1, Some("fr-CA"));
        let name = |track: &AudioTrack, locale| audio_track_name(track, locale, Some("en"));

        assert_eq!(name(&french.track, Locale::EnUs), "Canadian French");
        // French names a language in lower case, where the Player shows it as a label of its own
        assert_eq!(name(&french.track, Locale::FrFr), "Français canadien");
        assert_eq!(name(&french.track, Locale::PlPl), "Francuski kanadyjski");

        french.track.title = Some("VFQ".to_owned());
        assert_eq!(name(&french.track, Locale::EnUs), "Canadian French (VFQ)");
        french.track.title = Some("The \"long\" cut\n".to_owned());
        assert_eq!(
            name(&french.track, Locale::EnUs),
            "Canadian French (The long cut)"
        );
    }

    #[test]
    fn names_a_track_without_a_language_after_the_original() {
        let track = track(1, None);

        assert_eq!(
            audio_track_name(&track.track, Locale::EnUs, Some("ja")),
            "Japanese"
        );
        assert_eq!(
            audio_track_name(&track.track, Locale::EnUs, None),
            "Unknown language",
        );
    }

    #[test]
    fn offers_one_choice_per_language_and_region() {
        // A Spanish track is in none of the languages the Player offers
        let film = video(
            vec![
                text_track(1, "en"),
                text_track(2, "fr"),
                text_track(3, "fr-CA"),
                text_track(4, "es"),
            ],
            "en",
        );

        let names = subtitle_names(&film, &subtitle_preferences(None, &[]));

        // The menu lists them by name, in the User's Locale
        assert_eq!(names, ["Canadian French", "English", "French"]);
    }

    #[test]
    fn offers_the_contents_original_language() {
        let film = video(vec![text_track(1, "ja"), text_track(2, "de")], "ja");

        let names = subtitle_names(&film, &subtitle_preferences(None, &[]));

        assert_eq!(names, ["Japanese"]);
    }

    #[test]
    fn offers_an_sdh_track_when_its_language_has_no_other() {
        let film = video(vec![sdh(1, "en"), sdh(2, "fr"), text_track(3, "fr")], "en");

        let names = subtitle_names(&film, &subtitle_preferences(None, &[]));

        assert_eq!(names, ["English (SDH)", "French"]);
    }

    #[test]
    fn offers_the_sdh_track_first_to_a_user_who_prefers_sdh() {
        let both = video(vec![text_track(1, "en"), sdh(2, "en")], "en");
        let only_regular = video(vec![text_track(1, "en")], "en");
        let only_sdh = video(vec![sdh(1, "en")], "en");
        let regular_first = subtitle_preferences(None, &[]);
        let sdh_first = prefers_sdh(regular_first.clone());

        assert_eq!(subtitle_names(&both, &regular_first), ["English"]);
        assert_eq!(subtitle_names(&both, &sdh_first), ["English (SDH)"]);
        for preferences in [regular_first, sdh_first] {
            assert_eq!(subtitle_names(&only_regular, &preferences), ["English"]);
            assert_eq!(subtitle_names(&only_sdh, &preferences), ["English (SDH)"]);
        }
    }

    #[test]
    fn starts_with_the_sdh_track_unless_the_audio_needs_no_subtitles() {
        let film = video(vec![text_track(1, "en"), sdh(2, "en")], "en");
        let english = Some(TrackLanguage::En);

        let over_english = prefers_sdh(subtitle_preferences(english, &[]));
        let not_over_english = prefers_sdh(subtitle_preferences(english, &[TrackLanguage::En]));

        assert_eq!(
            default_subtitles(&film, &over_english).as_deref(),
            Some("English (SDH)"),
        );
        assert_eq!(default_subtitles(&film, &not_over_english), None);
    }

    #[test]
    fn shows_the_forced_track_of_the_audio_while_subtitles_are_off() {
        let mut film = video(
            vec![
                forced(1, "fr"),
                forced(2, "fr-CA"),
                text_track(3, "fr"),
                forced(4, "en"),
            ],
            "en",
        );
        film.audio_tracks = vec![
            track(11, Some("fr")),
            track(12, Some("fr-CA")),
            track(13, Some("fr-BE")),
            // In the original language
            track(14, None),
            track(15, Some("pl")),
        ];

        assert_eq!(
            forced_names(&film, &subtitle_preferences(None, &[])),
            [
                Some("French (forced)"),
                Some("Canadian French (forced)"),
                Some("French (forced)"),
                Some("English (forced)"),
                None,
            ]
            .map(|name| name.map(ToOwned::to_owned)),
        );
    }

    #[test]
    fn reads_both_written_forms_of_norwegian_with_norwegian_audio() {
        let mut film = video(vec![text_track(1, "nb"), forced(2, "no")], "no");
        film.audio_tracks = vec![track(11, Some("nb")), track(12, Some("nn"))];
        let languages = |tracks: Vec<PlayerTrack>| -> Vec<Option<String>> {
            tracks.into_iter().map(|track| track.language).collect()
        };

        let tracks = player_tracks(&film, &subtitle_preferences(None, &[]));

        let forced_id = Some(film.text_tracks[1].id);
        assert!(
            tracks
                .audio
                .iter()
                .all(|audio| audio.forced_text_track_id == forced_id)
        );
        assert_eq!(languages(tracks.subtitles), [Some("nb".to_owned())]);
    }

    #[test]
    fn never_shows_forced_pictures() {
        let mut pictures = forced(1, "en");
        pictures.track.codec = "hdmv_pgs_subtitle".to_owned();
        let film = video(vec![pictures], "en");

        assert_eq!(
            forced_names(&film, &subtitle_preferences(None, &[])),
            [None]
        );
    }

    #[test]
    fn shows_the_choice_in_place_of_each_track_it_can_stream() {
        let mut pictures = text_track(6, "en");
        pictures.track.codec = "hdmv_pgs_subtitle".to_owned();
        let film = video(
            vec![
                text_track(1, "en"),
                sdh(2, "en"),
                forced(3, "en"),
                // Another region, which has no SDH track
                text_track(4, "en-GB"),
                text_track(5, "es"),
                pictures,
            ],
            "en",
        );
        let id = |stream_index: usize| film.text_tracks[stream_index - 1].id;

        let regular_first = text_track_choice_by_track(&film, &subtitle_preferences(None, &[]));
        let sdh_first =
            text_track_choice_by_track(&film, &prefers_sdh(subtitle_preferences(None, &[])));

        assert_eq!(
            regular_first,
            HashMap::from([(id(1), id(1)), (id(2), id(1)), (id(4), id(4)),]),
        );
        assert_eq!(
            sdh_first,
            HashMap::from([(id(1), id(2)), (id(2), id(2)), (id(4), id(4)),]),
        );
    }

    #[test]
    fn never_offers_a_forced_track() {
        let film = video(
            vec![text_track(1, "en"), forced(2, "en"), forced(3, "fr")],
            "en",
        );

        let names = subtitle_names(&film, &subtitle_preferences(None, &[]));

        assert_eq!(names, ["English"]);
    }

    #[test]
    fn offers_polish_and_names_the_kinds_of_tracks_in_the_locale() {
        let film = video(
            vec![forced(1, "en"), sdh(2, "en"), text_track(3, "pl")],
            "en",
        );
        let names_in = |locale| {
            let preferences = UserPreferences {
                locale,
                ..subtitle_preferences(None, &[])
            };
            let mut names = subtitle_names(&film, &preferences);
            names.extend(forced_names(&film, &preferences).into_iter().flatten());
            names
        };

        assert_eq!(
            names_in(Locale::PlPl),
            [
                "Angielski (dla niesłyszących)",
                "Polski",
                "Angielski (wymuszone)",
            ],
        );
        assert_eq!(
            names_in(Locale::FrFr),
            ["Anglais (SME)", "Polonais", "Anglais (forcés)"],
        );
        assert_eq!(
            names_in(Locale::EnUs),
            ["English (SDH)", "Polish", "English (forced)"],
        );
    }

    #[test]
    fn never_offers_picture_subtitles() {
        let mut pictures = text_track(1, "en");
        pictures.track.codec = "hdmv_pgs_subtitle".to_owned();
        let film = video(vec![pictures, text_track(2, "fr")], "en");

        let names = subtitle_names(&film, &subtitle_preferences(None, &[]));

        assert_eq!(names, ["French"]);
    }

    #[test]
    fn never_offers_a_track_without_a_language() {
        let mut without_a_language = text_track(1, "en");
        without_a_language.track.language = None;
        let film = video(vec![without_a_language], "en");

        let names = subtitle_names(&film, &subtitle_preferences(None, &[]));

        assert!(names.is_empty(), "{names:?}");
    }

    #[test]
    fn starts_with_the_preferred_subtitle_language() {
        let film = video(vec![text_track(1, "en"), text_track(2, "fr")], "en");
        let preferences = subtitle_preferences(Some(TrackLanguage::Fr), &[TrackLanguage::Fr]);

        let preferred = default_subtitles(&film, &preferences);

        assert_eq!(preferred.as_deref(), Some("French"));
    }

    #[test]
    fn starts_with_the_subtitles_of_the_users_region() {
        let french_regions = vec![
            text_track(1, "fr-CA"),
            text_track(2, "fr"),
            text_track(3, "fr-FR"),
        ];
        let film = video(french_regions, "en");
        let preferences = UserPreferences {
            locale: Locale::FrFr,
            ..subtitle_preferences(Some(TrackLanguage::Fr), &[])
        };

        let preferred = default_subtitles(&film, &preferences);

        assert_eq!(preferred.as_deref(), Some("Fran\u{e7}ais (France)"));
    }

    #[test]
    fn starts_with_the_subtitles_without_a_region_when_the_users_has_none() {
        let preferences = UserPreferences {
            locale: Locale::FrFr,
            ..subtitle_preferences(Some(TrackLanguage::Fr), &[])
        };
        let film = video(vec![text_track(1, "fr-CA"), text_track(2, "fr")], "en");

        let preferred = default_subtitles(&film, &preferences);
        assert_eq!(preferred.as_deref(), Some("Fran\u{e7}ais"));

        // A language with one region only, which the User reads all the same
        let canadian = video(vec![text_track(1, "fr-CA")], "en");
        assert_eq!(
            default_subtitles(&canadian, &preferences).as_deref(),
            Some("Fran\u{e7}ais canadien"),
        );
    }

    #[test]
    fn starts_with_subtitles_off_when_the_audio_needs_none() {
        // A User who wants French subtitles, but none for French audio, playing a French film
        let film = video(vec![text_track(1, "fr"), forced(2, "fr")], "fr");
        let preferences = subtitle_preferences(Some(TrackLanguage::Fr), &[TrackLanguage::Fr]);

        assert_eq!(preferred_tracks(&film, &preferences).text_track_id, None);
    }

    #[test]
    fn starts_with_subtitles_off_when_the_preferred_language_only_has_a_forced_track() {
        let film = video(vec![forced(1, "fr"), text_track(2, "en")], "en");
        let preferences = subtitle_preferences(Some(TrackLanguage::Fr), &[]);

        assert_eq!(preferred_tracks(&film, &preferences).text_track_id, None);
    }

    #[test]
    fn numbers_the_tracks_that_share_a_name() {
        let mut film = video(Vec::new(), "en");
        film.audio_tracks = vec![
            track(1, Some("en")),
            track(2, Some("en")),
            track(3, Some("fr")),
            track(4, Some("en")),
        ];

        let tracks = player_tracks(&film, &preferences(AudioLanguage::Original));

        let names: Vec<_> = tracks.audio.iter().map(|audio| &audio.track.name).collect();
        assert_eq!(names, ["English", "English 2", "French", "English 3"]);
    }

    /// An Episode with French, Canadian French and English audio, and these Text Tracks. Its
    /// tracks' IDs start at `first_id`, as each file has its own.
    fn episode(first_id: u128, languages: &[&str], text_tracks: &[(&str, bool)]) -> SavedVideo {
        let id = |index: usize| TrackId::new(Uuid::from_u128(first_id + index as u128));
        let mut film = video(Vec::new(), "en");
        film.audio_tracks = languages
            .iter()
            .enumerate()
            .map(|(index, language)| SavedAudioTrack {
                id: id(index),
                ..track(1, Some(language))
            })
            .collect();
        film.text_tracks = text_tracks
            .iter()
            .enumerate()
            .map(|(index, (language, is_forced))| {
                let mut saved = text_track(1, language);
                saved.id = id(100 + index);
                saved.track.is_forced = *is_forced;
                saved
            })
            .collect();
        film
    }

    /// The languages the second Episode starts in after the first one, which played its tracks at
    /// these places. No subtitles for off.
    fn languages_after(
        first: &SavedVideo,
        audio: usize,
        text: Option<usize>,
        second: &SavedVideo,
        preferences: &UserPreferences,
    ) -> (Option<String>, Option<String>) {
        let last_tracks = PlayingTracks {
            audio_track_id: Some(first.audio_tracks[audio].id),
            text_track_id: text.map(|index| first.text_tracks[index].id),
        };
        let tracks = tracks_after(first, last_tracks, second, preferences);

        let audio = second
            .audio_tracks
            .iter()
            .find(|saved| Some(saved.id) == tracks.audio_track_id)
            .and_then(|saved| saved.track.language.clone());
        let text = second
            .text_tracks
            .iter()
            .find(|saved| Some(saved.id) == tracks.text_track_id)
            .and_then(|saved| saved.track.language.clone());
        (audio, text)
    }

    #[test]
    fn goes_on_in_the_languages_of_the_last_file() {
        let first = episode(1, &["en", "fr-CA"], &[("fr", false), ("fr", true)]);
        let second = episode(
            1000,
            &["en", "fr-FR", "fr-CA"],
            &[("en", false), ("fr", true), ("fr", false)],
        );
        let preferences = subtitle_preferences(Some(TrackLanguage::En), &[]);
        let after = |text| languages_after(&first, 1, text, &second, &preferences);

        let audio = Some("fr-CA".to_owned());
        assert_eq!(after(Some(0)), (audio.clone(), Some("fr".to_owned())));
        // Turned off, whatever the User prefers
        assert_eq!(after(None), (audio.clone(), None));
        // As an older app says while the forced subtitles show
        assert_eq!(after(Some(1)), (audio, None));
    }

    #[test]
    fn goes_on_in_the_closest_written_form_of_norwegian() {
        let first = episode(1, &["en", "nn-NO"], &[("nn-NO", false)]);
        let preferences = subtitle_preferences(None, &[]);
        let after = |languages: &[&str]| {
            let text_tracks: Vec<(&str, bool)> = languages
                .iter()
                .map(|language| (*language, false))
                .collect();
            let mut second = episode(1000, languages, &text_tracks);
            second.original_language = Some("no".to_owned());
            languages_after(&first, 1, Some(0), &second, &preferences)
        };
        let both = |language: &str| (Some(language.to_owned()), Some(language.to_owned()));

        assert_eq!(after(&["en", "nb", "nn"]), both("nn"));
        assert_eq!(after(&["en", "nb"]), both("nb"));
    }

    #[test]
    fn keeps_the_subtitles_when_the_player_cannot_tell_the_audio() {
        let first = episode(1, &["fr"], &[("fr", false)]);
        let second = episode(1000, &["fr", "en"], &[("en", false), ("fr", false)]);
        let last_tracks = PlayingTracks {
            audio_track_id: None,
            text_track_id: Some(first.text_tracks[0].id),
        };
        let preferences = subtitle_preferences(Some(TrackLanguage::En), &[]);

        let tracks = tracks_after(&first, last_tracks, &second, &preferences);

        assert_eq!(
            tracks,
            PlayingTracks {
                audio_track_id: Some(second.audio_tracks[1].id),
                text_track_id: Some(second.text_tracks[1].id),
            },
        );
    }

    #[test]
    fn goes_on_with_sdh_subtitles_for_a_user_who_prefers_sdh() {
        let first = episode(1, &["en"], &[("en", false)]);
        let mut second = episode(1000, &["en"], &[("en", false), ("en", false)]);
        second.text_tracks[1].track.is_sdh = true;
        let last_tracks = PlayingTracks {
            audio_track_id: Some(first.audio_tracks[0].id),
            text_track_id: Some(first.text_tracks[0].id),
        };
        let preferences = prefers_sdh(subtitle_preferences(None, &[]));

        let tracks = tracks_after(&first, last_tracks, &second, &preferences);

        assert_eq!(tracks.text_track_id, Some(second.text_tracks[1].id));
    }

    #[test]
    fn goes_on_in_the_preferred_languages_when_a_file_lacks_the_last_ones() {
        let first = episode(1, &["fr"], &[("fr", false)]);
        let second = episode(1000, &["de", "en"], &[("en", false)]);
        let preferences = subtitle_preferences(Some(TrackLanguage::En), &[]);

        assert_eq!(
            languages_after(&first, 0, Some(0), &second, &preferences),
            (Some("en".to_owned()), Some("en".to_owned())),
        );
    }

    #[test]
    fn starts_without_subtitles_when_no_choice_matches() {
        let film = video(vec![text_track(1, "en")], "en");
        let preferences = subtitle_preferences(Some(TrackLanguage::Fr), &[]);

        assert_eq!(default_subtitles(&film, &preferences), None);
    }
}
