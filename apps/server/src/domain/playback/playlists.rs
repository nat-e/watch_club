//! The HLS playlists a player reads: the User's master playlist, which lists the Qualities, Audio
//! Tracks and Text Track Choices of a Media File, and the media playlist of each stream, which
//! lists its segments.
//!
//! Every URL they write carries the stream token of the request they answer, as players send no
//! cookie or header with the files they fetch next.

use std::fmt::Write;

use super::{
    audio,
    qualities::Quality,
    segments::Segments,
    store::MediaFileVideo,
    stream_path::StreamId,
    tracks::{
        audio_track_language, audio_track_name, preferred_audio_track, preferred_text_track,
        text_track_choices,
    },
};
use crate::domain::accounts::preferences::UserPreferences;

/// The group that holds every Audio Track of a Media File, which each Quality plays with
const AUDIO_GROUP: &str = "audio";

/// The group that holds every Text Track Choice of a Media File, which each Quality plays with
const SUBTITLES_GROUP: &str = "subtitles";

/// About how long a segment's two lines are in a media playlist, without its token: enough to
/// write a long playlist without growing it again
const SEGMENT_LINES_LENGTH: usize = 80;

/// Returns the User's master playlist of the Media File: its Qualities, Audio Tracks and Text
/// Track Choices, named in their Locale, with their Preferred Audio Track and Preferred Text Track
/// as the defaults.
pub(super) fn master_playlist(
    video: &MediaFileVideo,
    qualities: &[Quality],
    preferences: &UserPreferences,
    stream_token: &str,
) -> String {
    let mut playlist = String::from("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-INDEPENDENT-SEGMENTS\n");
    let original_language = video.original_language.as_deref();

    let preferred = preferred_audio_track(&video.audio_tracks, preferences, original_language);
    for track in &video.audio_tracks {
        let stream = StreamId::Audio { track: track.id };
        let is_default = preferred.is_some_and(|preferred| preferred.id == track.id);
        let name = audio_track_name(track, preferences.locale, original_language);
        let _ = writeln!(
            playlist,
            "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"{AUDIO_GROUP}\",{},CHANNELS=\"{}\",URI=\"{}\"",
            track_attributes(&name, track.language.as_deref(), is_default),
            audio::CHANNELS,
            url(&stream.playlist_path(), stream_token),
        );
    }

    let choices = text_track_choices(&video.text_tracks, preferences.locale, original_language);
    let preferred_text = preferred_text_track(
        &choices,
        preferences,
        audio_track_language(preferred, original_language),
    );
    for choice in &choices {
        let stream = StreamId::Subtitles {
            track: choice.track.id,
        };
        let is_default =
            preferred_text.is_some_and(|preferred| preferred.track.id == choice.track.id);
        let _ = writeln!(
            playlist,
            "#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"{SUBTITLES_GROUP}\",{},URI=\"{}\"",
            track_attributes(&choice.name, choice.track.language.as_deref(), is_default),
            url(&stream.playlist_path(), stream_token),
        );
    }

    let has_audio = !video.audio_tracks.is_empty();
    for quality in qualities {
        let stream = StreamId::Video {
            track: video.video_track.id,
            quality: quality.name,
        };
        let codecs = stream_codecs(quality, has_audio)
            .map(|codecs| format!(",CODECS=\"{codecs}\""))
            .unwrap_or_default();
        let audio = if has_audio {
            format!(",AUDIO=\"{AUDIO_GROUP}\"")
        } else {
            String::new()
        };
        let subtitles = if choices.is_empty() {
            String::new()
        } else {
            format!(",SUBTITLES=\"{SUBTITLES_GROUP}\"")
        };
        let bandwidth = quality.bandwidth.max(1);
        let _ = writeln!(
            playlist,
            "#EXT-X-STREAM-INF:BANDWIDTH={bandwidth},RESOLUTION={}x{}{codecs}{audio}{subtitles}\n{}",
            quality.width,
            quality.height,
            url(&stream.playlist_path(), stream_token),
        );
    }

    playlist
}

/// Returns the media playlist of the stream: its segments, which exist once a player asks for
/// them, with the header that video and audio segments need.
pub(super) fn media_playlist(stream: StreamId, segments: &Segments, stream_token: &str) -> String {
    let map = stream
        .header_url()
        .map(|header| format!("#EXT-X-MAP:URI=\"{}\"\n", url(&header, stream_token)))
        .unwrap_or_default();
    let header = format!(
        "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:{}\n\
         #EXT-X-MEDIA-SEQUENCE:0\n{map}",
        segments.target_duration(),
    );
    // Each segment takes a line of its length and a line of its URL, which the token lengthens
    let mut playlist = String::with_capacity(
        header.len() + segments.count() * (SEGMENT_LINES_LENGTH + stream_token.len()),
    );
    playlist.push_str(&header);

    for number in 0..segments.count() {
        let _ = writeln!(
            playlist,
            "#EXTINF:{:.3},\n{}",
            segments.duration(number),
            url(&stream.segment_url(number), stream_token),
        );
    }

    playlist.push_str("#EXT-X-ENDLIST\n");
    playlist
}

/// Returns the codecs of a Quality's video with the audio it plays with, or None when WatchClub
/// can't name the video's, which players then read from its first segment.
fn stream_codecs(quality: &Quality, has_audio: bool) -> Option<String> {
    let video = quality.codecs.as_deref()?;
    if has_audio {
        Some(format!("{video},{}", audio::CODECS))
    } else {
        Some(video.to_owned())
    }
}

/// Returns the attributes every track of the master playlist carries: its name in the User's
/// Locale, its language, and whether the Media File starts with it.
///
/// A track the Media File doesn't start with is never selected on its own, so that the player's
/// own language settings don't override the User's.
fn track_attributes(name: &str, language: Option<&str>, is_default: bool) -> String {
    let language = language
        .map(|language| format!(",LANGUAGE=\"{}\"", attribute_text(language)))
        .unwrap_or_default();
    let default = if is_default { "YES" } else { "NO" };

    format!(
        "NAME=\"{}\"{language},DEFAULT={default},AUTOSELECT={default}",
        attribute_text(name),
    )
}

/// Returns the URL of a stream file, relative to the playlist that writes it, with the token the
/// player must send back.
fn url(path: &str, stream_token: &str) -> String {
    format!("{path}?token={stream_token}")
}

/// Returns the text without the quotes and line breaks that would break the attribute it goes in.
fn attribute_text(text: &str) -> String {
    text.replace(['"', '\r', '\n'], "")
}
