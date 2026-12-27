//! The HLS playlists a player reads: the User's master playlist, which lists the Qualities, Audio
//! Tracks, Text Track Choices and Forced Text Tracks of a Media File, and the media playlist of each
//! stream, which lists its segments.
//!
//! Every URL they write carries the stream token of the request they answer, as players send no
//! cookie or header with the files they fetch next.

use std::fmt::Write;

use super::{
    audio,
    bit_rates::BitRates,
    qualities::Quality,
    segments::Segments,
    stream_path::StreamId,
    tracks::{self, PlayerTrack, PlayingTracks},
};
use crate::domain::{accounts::preferences::UserPreferences, library::media_files::SavedVideo};

/// The group that holds every Audio Track of a Media File, which each Quality plays with
const AUDIO_GROUP: &str = "audio";

/// The group that holds every Text Track that a Media File can show, which each Quality plays with
const SUBTITLES_GROUP: &str = "subtitles";

/// About how long a segment's two lines are in a media playlist, without its token: enough to
/// write a long playlist without growing it again
const SEGMENT_LINES_LENGTH: usize = 80;

/// Returns the User's master playlist of the Media File: its Qualities, Audio Tracks and Text
/// Track Choices, named in their Locale, with the ones it starts with as the defaults.
///
/// It marks the Forced Text Tracks as `FORCED`, which HLS has for the subtitles that show while they're
/// off: Google's player on TVs, and the players with menus of their own, such as an Apple TV's, then
/// show them by themselves rather than list them.
pub(super) fn master_playlist(
    video: &SavedVideo,
    qualities: &[Quality],
    preferences: &UserPreferences,
    starting_tracks: PlayingTracks,
    stream_token: &str,
) -> String {
    let mut playlist = String::from("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-INDEPENDENT-SEGMENTS\n");
    let tracks = tracks::player_tracks(video, preferences);

    for audio in &tracks.audio {
        let track = &audio.track;
        let is_default = starting_tracks.audio_track_id == Some(track.id);
        let _ = writeln!(
            playlist,
            "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"{AUDIO_GROUP}\",{},CHANNELS=\"{}\",URI=\"{}\"",
            track_attributes(track, is_default, false),
            audio::CHANNELS,
            url(
                &StreamId::Audio { track: track.id }.playlist_path(),
                stream_token
            ),
        );
    }

    let starting_forced_track_id = tracks
        .audio
        .iter()
        .find(|audio| starting_tracks.audio_track_id == Some(audio.track.id))
        .and_then(|audio| audio.forced_text_track_id);
    let starting_shown_track_id = starting_tracks.text_track_id.or(starting_forced_track_id);
    let choices = tracks.subtitles.iter().map(|track| (track, ""));
    // The last ones, for a TV to find the Text Track Choices by their places
    let forced = tracks
        .forced_subtitles
        .iter()
        .map(|track| (track, ",FORCED=YES"));
    for (track, forced_attribute) in choices.chain(forced) {
        let is_default = starting_shown_track_id == Some(track.id);
        let _ = writeln!(
            playlist,
            "#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"{SUBTITLES_GROUP}\",{}{forced_attribute},URI=\"{}\"",
            track_attributes(track, is_default, !forced_attribute.is_empty()),
            url(
                &StreamId::Subtitles { track: track.id }.playlist_path(),
                stream_token
            ),
        );
    }

    // Every Quality plays with an Audio Track when the Media File has one, so each one's codecs
    // and bit rates count that audio in
    let has_audio = !tracks.audio.is_empty();
    let audio_bit_rates = if has_audio {
        BitRates::steady(audio::BIT_RATE)
    } else {
        BitRates::steady(0)
    };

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
        let subtitles = if tracks.subtitles.is_empty() && tracks.forced_subtitles.is_empty() {
            String::new()
        } else {
            format!(",SUBTITLES=\"{SUBTITLES_GROUP}\"")
        };
        // HLS states a bit rate as a positive number of bits per second
        let bit_rates = quality.bit_rates + audio_bit_rates;
        let bandwidth = bit_rates.peak.max(1);
        let average_bandwidth = bit_rates.average.max(1);
        let _ = writeln!(
            playlist,
            "#EXT-X-STREAM-INF:BANDWIDTH={bandwidth},AVERAGE-BANDWIDTH={average_bandwidth},\
             RESOLUTION={}x{}{codecs}{audio}{subtitles}\n{}",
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
/// Locale, its language, and whether it's the default, which the Media File starts with.
///
/// A track the Media File doesn't start with is never selected on its own, so that the player's
/// own language settings don't override the User's. A Forced Text Track is: Apple's players only show
/// it by themselves, once subtitles are off, when they may select it.
fn track_attributes(track: &PlayerTrack, is_default: bool, is_forced: bool) -> String {
    let language = track
        .language
        .as_deref()
        .map(|language| format!(",LANGUAGE=\"{}\"", language.replace(['"', '\r', '\n'], "")))
        .unwrap_or_default();
    let default = if is_default { "YES" } else { "NO" };
    let autoselect = if is_default || is_forced { "YES" } else { "NO" };

    format!(
        "NAME=\"{}\"{language},DEFAULT={default},AUTOSELECT={autoselect}",
        track.name,
    )
}

/// Returns the URL of a stream file, relative to the playlist that writes it, with the token the
/// player must send back.
fn url(path: &str, stream_token: &str) -> String {
    format!("{path}?token={stream_token}")
}
