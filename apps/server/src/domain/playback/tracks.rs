//! The tracks a Media File offers in the Player: its Audio Tracks and its Text Track Choices,
//! which ones it starts with, and how the master playlist names them in the User's Locale.

mod names;

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::domain::{
    accounts::preferences::{Locale, TrackLanguage, UserPreferences},
    library::{
        media_files::{SavedAudioTrack, SavedTextTrack, SavedVideo},
        tracks::{TextTrack, TrackId, filter_by_language, region_of, same_language},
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

    let audio_languages: Vec<Option<&str>> = video
        .audio_tracks
        .iter()
        .map(|saved| audio_track_language(saved, &video.audio_tracks, original_language))
        .collect();
    let audio_names = names::audio_track_names(
        video
            .audio_tracks
            .iter()
            .map(|saved| &saved.track)
            .zip(audio_languages.iter().copied()),
        original_language,
        preferences.locale,
    );
    let audio: Vec<PlayerTrack> = video
        .audio_tracks
        .iter()
        .zip(audio_names)
        .zip(&audio_languages)
        .map(|((saved, name), language)| PlayerTrack {
            id: saved.id,
            name,
            language: language.map(ToOwned::to_owned),
        })
        .collect();

    let mut subtitles = named_text_tracks(
        &text_track_choices(&video.text_tracks, original_language, preferences),
        preferences.locale,
    );
    subtitles.sort_by(|track, other| track.name.cmp(&other.name));

    let forced_by_audio: Vec<Option<&SavedTextTrack>> = audio_languages
        .iter()
        .map(|language| forced_text_track(video, (*language)?, preferences.locale))
        .collect();
    // Several Audio Tracks can share one
    let mut forced_ids: HashSet<TrackId> = HashSet::new();
    let forced_text_tracks: Vec<&SavedTextTrack> = forced_by_audio
        .iter()
        .flatten()
        .filter(|forced| forced_ids.insert(forced.id))
        .copied()
        .collect();
    let forced_subtitles = named_text_tracks(&forced_text_tracks, preferences.locale);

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

/// Returns the Text Tracks as the Player lists them, in the same order, each named in the Locale.
fn named_text_tracks(tracks: &[&SavedTextTrack], locale: Locale) -> Vec<PlayerTrack> {
    let names = names::text_track_names(tracks.iter().map(|saved| &saved.track), locale);
    tracks
        .iter()
        .zip(names)
        .map(|(saved, name)| PlayerTrack {
            id: saved.id,
            name,
            language: saved.track.language.clone(),
        })
        .collect()
}

/// Returns the Forced Text Track that shows with audio in this language while subtitles are off: the
/// one in that language that the Player can stream. Of several regions, it's the audio's, else the
/// User's.
fn forced_text_track<'a>(
    video: &'a SavedVideo,
    audio_language: &str,
    locale: Locale,
) -> Option<&'a SavedTextTrack> {
    let original_language = video.original_language.as_deref();
    let forced = video
        .text_tracks
        .iter()
        .filter(|saved| saved.track.is_forced && is_streamable(&saved.track, original_language));
    let forced = text_tracks_in(forced, audio_language);

    forced
        .iter()
        .find(|saved| saved.track.language.as_deref() == Some(audio_language))
        .copied()
        .or_else(|| in_the_users_region(&forced, locale))
}

/// Returns the tracks the Media File starts with for the User: its Preferred Audio Track and its
/// Preferred Text Track.
pub(super) fn preferred_tracks(video: &SavedVideo, preferences: &UserPreferences) -> PlayingTracks {
    let original_language = video.original_language.as_deref();
    let audio = preferred_audio_track(&video.audio_tracks, preferences, original_language);
    let text = preferred_text_track(
        &text_track_choices(&video.text_tracks, original_language, preferences),
        preferences,
        playing_audio_language(audio, video),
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
        .and_then(|last| playing_audio_language(Some(last), last_video))
        .and_then(|language| audio_track_like(language, &video.audio_tracks, original_language))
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
                let audio_language = playing_audio_language(audio, video);
                preferred_text_track(&choices, preferences, audio_language)
            })
    });

    PlayingTracks {
        audio_track_id: audio.map(|audio| audio.id),
        text_track_id: text.map(|text| text.id),
    }
}

/// Returns the Audio Track in the language that another file played in, in the same region when
/// there's one, such as French from Canada.
fn audio_track_like<'a>(
    language: &str,
    tracks: &'a [SavedAudioTrack],
    original_language: Option<&str>,
) -> Option<&'a SavedAudioTrack> {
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
    let choices = text_tracks_in(choices.iter().copied(), language);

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
    original_language: Option<&str>,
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
    original_language: Option<&str>,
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

/// Returns the Audio Tracks a Media File can start with in this language, in the file's order: those
/// with its exact code when there are some, such as Nynorsk's.
fn dialogue_tracks_in<'a>(
    tracks: &'a [SavedAudioTrack],
    language: &str,
    original_language: Option<&str>,
) -> Vec<&'a SavedAudioTrack> {
    let tracks_with_languages = dialogue_tracks(tracks).into_iter().map(|saved| {
        (
            saved,
            audio_track_language(saved, tracks, original_language),
        )
    });
    filter_by_language(tracks_with_languages, language)
}

/// Returns the Audio Tracks a Media File can start with: a commentary or an audio description only
/// when it holds nothing else.
fn dialogue_tracks(tracks: &[SavedAudioTrack]) -> Vec<&SavedAudioTrack> {
    let dialogue: Vec<&SavedAudioTrack> = tracks
        .iter()
        .filter(|saved| saved.track.is_dialogue())
        .collect();
    if dialogue.is_empty() {
        tracks.iter().collect()
    } else {
        dialogue
    }
}

/// Returns the language that the Audio Track counts as, or None when nothing tells it.
///
/// Files often leave out the language of the audio they were made with, so a track without one
/// counts as in the Content's original language, unless another of the file's tracks says it's in
/// that language. A commentary or an audio description that says so doesn't count, as it goes with
/// audio in any language.
fn audio_track_language<'a>(
    saved: &'a SavedAudioTrack,
    tracks_of_file: &[SavedAudioTrack],
    original_language: Option<&'a str>,
) -> Option<&'a str> {
    let assumed_language = original_language.filter(|original| {
        !tracks_of_file
            .iter()
            .filter(|other| other.track.is_dialogue())
            .filter_map(|other| other.track.language.as_deref())
            .any(|language| same_language(language, original))
    });
    saved.track.language.as_deref().or(assumed_language)
}

/// Returns the language that the video plays in with this Audio Track, or with none, when it's the
/// Content's original language.
fn playing_audio_language<'a>(
    audio: Option<&'a SavedAudioTrack>,
    video: &'a SavedVideo,
) -> Option<&'a str> {
    let original_language = video.original_language.as_deref();
    match audio {
        Some(saved) => audio_track_language(saved, &video.audio_tracks, original_language),
        None => original_language,
    }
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
        &text_tracks_in(choices.iter().copied(), wanted),
        preferences.locale,
    )
}

/// Returns the Text Track that suits the User best among those reading the same language, such as
/// French and French (Canada): the one in the region of the User's Locale, else the one without a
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
            .is_some_and(|region| region == locale.country())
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

/// Returns the Text Tracks in this language, whatever their regions, in their order: those with its
/// exact code when there are some, such as Nynorsk's.
fn text_tracks_in<'a>(
    tracks: impl IntoIterator<Item = &'a SavedTextTrack>,
    language: &str,
) -> Vec<&'a SavedTextTrack> {
    filter_by_language(
        tracks
            .into_iter()
            .map(|saved| (saved, saved.track.language.as_deref())),
        language,
    )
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
            tracks::{AudioTrack, Keyframe, TrackId, VideoTrack},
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
    fn prefers_a_track_that_says_its_language_to_one_without() {
        let original = |languages: [Option<&str>; 2], original_language| {
            let tracks = [track(1, languages[0]), track(2, languages[1])];
            original_audio_track(&tracks, Some(original_language))
                .and_then(|saved| saved.track.language.clone())
        };

        for original_language in ["no", "nn"] {
            for languages in [[Some("nb"), None], [None, Some("nb")]] {
                assert_eq!(
                    original(languages, original_language).as_deref(),
                    Some("nb"),
                    "{languages:?}"
                );
            }
        }
        assert_eq!(
            original([None, Some("en-GB")], "en").as_deref(),
            Some("en-GB")
        );
        // Of another language
        assert_eq!(original([Some("fr"), None], "no"), None);
    }

    #[test]
    fn gives_an_untagged_track_one_language_everywhere() {
        let audio = |languages: &[Option<&str>], original_language: Option<&str>| {
            let mut film = video(vec![forced(1, "en")], "en");
            film.original_language = original_language.map(ToOwned::to_owned);
            film.audio_tracks = (11..)
                .zip(languages)
                .map(|(stream_index, language)| track(stream_index, *language))
                .collect();
            // A commentary counts as the others do
            film.audio_tracks[0].track.is_commentary = true;

            player_tracks(&film, &subtitle_preferences(None, &[]))
                .audio
                .into_iter()
                .map(|audio| {
                    let has_forced_subtitles = audio.forced_text_track_id.is_some();
                    (audio.track.name, audio.track.language, has_forced_subtitles)
                })
                .collect::<Vec<_>>()
        };
        let expected = |name: &str, language: Option<&str>, has_forced_subtitles| {
            (
                name.to_owned(),
                language.map(ToOwned::to_owned),
                has_forced_subtitles,
            )
        };

        assert_eq!(
            audio(&[None, None, Some("fr")], Some("en")),
            [
                expected("English (Commentary)", Some("en"), true),
                expected("English - Original", Some("en"), true),
                expected("French", Some("fr"), false),
            ]
        );
        // Another one says it's in the original language, whatever its region
        assert_eq!(
            audio(&[None, None, Some("en-GB")], Some("en")),
            [
                expected("Unknown language (Commentary)", None, false),
                expected("Unknown language", None, false),
                expected("English (United Kingdom) - Original", Some("en-GB"), true),
            ]
        );
        assert_eq!(
            audio(&[None, None], None),
            [
                expected("Unknown language (Commentary)", None, false),
                expected("Unknown language", None, false),
            ]
        );
    }

    #[test]
    fn starts_on_untagged_audio_whose_commentary_is_in_the_original_language() {
        let mut film = video(Vec::new(), "en");
        let mut french_dub = track(2, Some("fr"));
        french_dub.track.is_default = true;
        let mut commentary = track(3, Some("en"));
        commentary.track.is_commentary = true;
        let mut audio_description = track(4, Some("en"));
        audio_description.track.is_audio_description = true;
        film.audio_tracks = vec![track(1, None), french_dub, commentary, audio_description];
        let preferences = preferences(AudioLanguage::Original);

        let names: Vec<String> = player_tracks(&film, &preferences)
            .audio
            .into_iter()
            .map(|audio| audio.track.name)
            .collect();

        assert_eq!(
            preferred_tracks(&film, &preferences).audio_track_id,
            Some(film.audio_tracks[0].id)
        );
        assert_eq!(
            names,
            [
                "English - Original",
                "French",
                "English (Commentary)",
                "English (Audio description)",
            ]
        );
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
        assert_eq!(names, ["English", "French", "French (Canada)"]);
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
            // In the original language, as no other is
            track(14, None),
            track(15, Some("pl")),
        ];

        assert_eq!(
            forced_names(&film, &subtitle_preferences(None, &[])),
            [
                Some("French (forced)"),
                Some("French (Canada, forced)"),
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
            Some("Fran\u{e7}ais (Canada)"),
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

    /// An Episode with audio in these languages, and these Text Tracks. Its tracks' IDs start at
    /// `first_id`, as each file has its own.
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
    fn goes_on_in_the_original_language_only_when_the_last_audio_counted_as_it() {
        let mut first = episode(1, &["en", "en"], &[]);
        let second = episode(1000, &["fr", "en"], &[]);
        let preferences = preferences(AudioLanguage::Fr);
        let audio_after =
            |first: &SavedVideo| languages_after(first, 0, None, &second, &preferences).0;

        first.audio_tracks[0].track.language = None;
        // Unknown, as the other one is in English: the User's preferences decide
        assert_eq!(audio_after(&first).as_deref(), Some("fr"));

        first.audio_tracks[1].track.language = Some("de".to_owned());
        assert_eq!(audio_after(&first).as_deref(), Some("en"));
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
