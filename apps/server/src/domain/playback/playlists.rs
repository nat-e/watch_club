//! The HLS playlists a player reads: the User's master playlist, which lists the Qualities and
//! Audio Tracks of a Media File, and the media playlist of each stream, which lists its segments.
//!
//! Every URL they write carries the stream token of the request they answer, as players send no
//! cookie or header with the files they fetch next.

use std::fmt::Write;

use super::{
    qualities::Quality,
    segments::Segments,
    store::MediaFileVideo,
    stream_path::StreamId,
    tracks::{audio_track_name, preferred_audio_track},
};
use crate::domain::accounts::preferences::UserPreferences;

/// The group that holds every Audio Track of a Media File, which each Quality plays with
const AUDIO_GROUP: &str = "audio";

/// Stereo AAC-LC, which every Audio Track plays in, in RFC 6381
const AUDIO_CODECS: &str = "mp4a.40.2";

/// About how long a segment's two lines are in a media playlist, without its token: enough to
/// write a long playlist without growing it again
const SEGMENT_LINES_LENGTH: usize = 80;

/// Returns the User's master playlist of the Media File: its Qualities and Audio Tracks, named in
/// their Locale, with their Preferred Audio Track as the default.
pub(super) fn master_playlist(
    video: &MediaFileVideo,
    qualities: &[Quality],
    preferences: &UserPreferences,
    stream_token: &str,
) -> String {
    let mut playlist = String::from("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-INDEPENDENT-SEGMENTS\n");

    let preferred = preferred_audio_track(
        &video.audio_tracks,
        preferences,
        video.original_language.as_deref(),
    );
    for track in &video.audio_tracks {
        let stream = StreamId::Audio { track: track.id };
        let is_default = preferred.is_some_and(|preferred| preferred.id == track.id);
        let name = attribute_text(&audio_track_name(
            track,
            preferences.locale,
            video.original_language.as_deref(),
        ));
        let language = track
            .language
            .as_deref()
            .map(|language| format!(",LANGUAGE=\"{}\"", attribute_text(language)))
            .unwrap_or_default();
        let default = if is_default { "YES" } else { "NO" };
        let url = url(&stream.playlist_path(), stream_token);
        let _ = writeln!(
            playlist,
            "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"{AUDIO_GROUP}\",NAME=\"{name}\"{language},\
             DEFAULT={default},AUTOSELECT={default},CHANNELS=\"2\",URI=\"{url}\"",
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
        let bandwidth = quality.bandwidth.max(1);
        let _ = writeln!(
            playlist,
            "#EXT-X-STREAM-INF:BANDWIDTH={bandwidth},RESOLUTION={}x{}{codecs}{audio}\n{}",
            quality.width,
            quality.height,
            url(&stream.playlist_path(), stream_token),
        );
    }

    playlist
}

/// Returns the media playlist of the stream: its segments, which exist once a player asks for
/// them, with the header they all need.
pub(super) fn media_playlist(stream: StreamId, segments: &Segments, stream_token: &str) -> String {
    let header = format!(
        "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:{}\n\
         #EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"{}\"\n",
        segments.target_duration(),
        url(&stream.header_url(), stream_token),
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
        Some(format!("{video},{AUDIO_CODECS}"))
    } else {
        Some(video.to_owned())
    }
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
