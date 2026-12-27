/** The web Player's video as its Screen drives it: Video.js with hls.js. */
import type {HlsJsAdapter} from '@videojs/react/media/hlsjs-video';
import type {AudioTrackChoice, PlayingTracks} from '@watchclub/api';
import {isForcedSubtitles, subtitlesToShow} from '@watchclub/core/playback/forced-subtitles';
import type {ReadyStream} from '@watchclub/core/playback/player';
import {playlistName} from '@watchclub/core/playback/qualities';
import type {ScreenPlayer} from '@watchclub/core/playback-sessions/screen';
import Hls from 'hls.js';
import {followEngine} from '@/components/playback/hls-engine';

/** The events of the video that can change what it shows. */
const CHANGE_EVENTS = ['playing', 'pause', 'seeked', 'timeupdate'] as const;

/**
 * Returns the player of this video, which has none until it mounts. It can't tell its tracks without
 * hls.js, as in browsers that play HLS themselves, so those never connect.
 *
 * `lastPosition` returns the last position the video played, in seconds, or the one it starts at.
 */
export function createHlsPlayer(
  adapter: HlsJsAdapter | null,
  {
    mediaFileId,
    audioTracks,
    textTracks,
  }: Pick<ReadyStream, 'mediaFileId' | 'audioTracks' | 'textTracks'>,
  lastPosition: () => number,
): ScreenPlayer {
  // Until the browser played the video by itself, or refused to, the video says it's paused
  let hasStarted = false;

  return {
    shown: () => {
      const tracks = playingTracks(adapter, audioTracks);
      if (adapter === null || tracks === null || !hasStarted) {
        return null;
      }
      return {
        // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
        snapshot: {
          media_file_id: mediaFileId,
          position_seconds: currentPosition(adapter) ?? lastPosition(),
          is_paused: adapter.paused,
          tracks,
          quality: pickedQuality(adapter),
        },
        audio_tracks: audioTracks,
        text_tracks: textTracks,
        // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
        qualities: [],
      };
    },
    onChange: listener => {
      if (adapter === null) {
        return () => undefined;
      }
      return listenToVideo(adapter, () => {
        // By `canplaythrough`, the browser played the video by itself, or refused to
        hasStarted ||= !adapter.paused || adapter.readyState >= HTMLMediaElement.HAVE_ENOUGH_DATA;
        keepForcedSubtitles(adapter, audioTracks);
        listener();
      });
    },
    play: () => {
      // The browser can refuse, and the video then stays paused
      adapter?.play().catch(() => undefined);
    },
    pause: () => {
      adapter?.pause();
    },
    seek: positionSeconds => {
      if (adapter !== null) {
        adapter.currentTime = positionSeconds;
      }
    },
    pickAudio: trackId => {
      pickAudio(adapter, trackId);
    },
    pickSubtitles: trackId => {
      pickSubtitles(adapter, trackId);
    },
    pickQuality: () => undefined,
  };
}

/** Calls back at each event that can change what the video shows. Returns the function that ends it. */
function listenToVideo(adapter: HlsJsAdapter, onEvent: () => void): () => void {
  adapter.addEventListener('canplaythrough', onEvent);
  for (const event of CHANGE_EVENTS) {
    adapter.addEventListener(event, onEvent);
  }
  const {textTracks} = adapter;
  textTracks?.addEventListener('change', onEvent);
  const unfollowEngine = followEngine(adapter, engine => {
    engine.on(Hls.Events.AUDIO_TRACK_SWITCHING, onEvent);
    return () => {
      engine.off(Hls.Events.AUDIO_TRACK_SWITCHING, onEvent);
    };
  });

  return () => {
    adapter.removeEventListener('canplaythrough', onEvent);
    for (const event of CHANGE_EVENTS) {
      adapter.removeEventListener(event, onEvent);
    }
    textTracks?.removeEventListener('change', onEvent);
    unfollowEngine();
  };
}

/**
 * Returns where the video is, in seconds, or null until it's there: it says 0 until it moves to where
 * it starts, when it has no picture to show yet.
 */
function currentPosition({currentTime, readyState}: HlsJsAdapter): number | null {
  return currentTime > 0 || readyState >= HTMLMediaElement.HAVE_CURRENT_DATA ? currentTime : null;
}

/**
 * Returns the playlists of the tracks that hls.js plays. It can't tell before the video's metadata, as
 * hls.js only picks them once it has the playlists.
 */
function playingPlaylists(adapter: HlsJsAdapter | null) {
  const engine = adapter?.engine ?? null;
  if (adapter === null || engine === null || adapter.readyState < HTMLMediaElement.HAVE_METADATA) {
    return null;
  }

  // hls.js stays on the last subtitles once Video.js hides them, and for an instant as others show
  const shownTrack = Array.from(adapter.textTracks ?? []).find(track => track.mode === 'showing');
  return {
    audio: engine.audioTracks[engine.audioTrack],
    subtitles: engine.subtitleTracks.find(track => track.name === shownTrack?.label),
  };
}

/** Returns the tracks that play, or null while it can't tell. Subtitles are off while forced ones show. */
function playingTracks(
  adapter: HlsJsAdapter | null,
  audioTracks: readonly AudioTrackChoice[],
): PlayingTracks | null {
  const playing = playingPlaylists(adapter);
  if (playing === null) {
    return null;
  }

  const {audio, subtitles} = playing;
  const isOff = subtitles === undefined || isForcedSubtitles(audioTracks, subtitles.name);
  return {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    audio_track_id: playlistName(audio?.url),
    text_track_id: isOff ? null : playlistName(subtitles.url),
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  };
}

/** Returns the name of the Quality that the User picked, or null for Auto. */
function pickedQuality({engine}: HlsJsAdapter): string | null {
  // No level for Auto, where hls.js gives -1
  return playlistName(engine?.levels[engine.manualLevel]?.url[0]);
}

function pickAudio(adapter: HlsJsAdapter | null, trackId: string): void {
  const engine = adapter?.engine ?? null;
  const index = engine?.audioTracks.findIndex(({url}) => playlistName(url) === trackId) ?? -1;
  if (engine !== null && index !== -1) {
    engine.audioTrack = index;
  }
}

function pickSubtitles(adapter: HlsJsAdapter | null, trackId: string | null): void {
  // Null isn't looked for: it's also the name of a track without a playlist
  const picked =
    trackId === null
      ? null
      : adapter?.engine?.subtitleTracks.find(({url}) => playlistName(url) === trackId);
  if (picked !== undefined) {
    showSubtitles(adapter, picked?.name ?? null);
  }
}

/**
 * Shows the forced subtitles of the audio that plays while subtitles are off, as neither hls.js nor
 * Video.js does. Without hls.js, the browser does it.
 */
function keepForcedSubtitles(
  adapter: HlsJsAdapter,
  audioTracks: readonly AudioTrackChoice[],
): void {
  const playing = playingPlaylists(adapter);
  if (playing === null) {
    return;
  }
  const subtitles = playing.subtitles?.name ?? null;
  const wanted = subtitlesToShow(audioTracks, {audio: playing.audio?.name ?? null, subtitles});
  if (wanted !== subtitles) {
    showSubtitles(adapter, wanted);
  }
}

/** Shows the subtitles with this name, which no others have, or none. */
function showSubtitles(adapter: HlsJsAdapter | null, name: string | null): void {
  // Video.js then has hls.js load the ones that show
  for (const textTrack of adapter?.textTracks ?? []) {
    if (textTrack.kind === 'subtitles' || textTrack.kind === 'captions') {
      textTrack.mode = textTrack.label === name ? 'showing' : 'disabled';
    }
  }
}
