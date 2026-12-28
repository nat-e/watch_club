/** The web Player's video as its Screen drives it: Video.js with hls.js. */
import type {HlsJsAdapter} from '@videojs/react/media/hlsjs-video';
import type {AudioTrackChoice, PlayingTracks, QualityChoice} from '@watchclub/api';
import {isForcedSubtitles, subtitlesToShow} from '@watchclub/core/playback/forced-subtitles';
import type {StreamChoices} from '@watchclub/core/playback/player';
import {
  duplicateQualityIndices,
  playlistName,
  type StreamQualityLevel,
} from '@watchclub/core/playback/qualities';
import type {ScreenPlayer} from '@watchclub/core/playback-sessions/screen';
import Hls from 'hls.js';
import {followEngine} from '@/components/playback/hls-engine';

/** The events of the video that can change what it shows. */
const CHANGE_EVENTS = ['loadedmetadata', 'playing', 'pause', 'seeked', 'timeupdate'] as const;

/** The player of the web Player's video. */
export interface HlsPlayer extends ScreenPlayer {
  /**
   * Follows the video, and keeps to the Original without its copy, and to the forced subtitles of the
   * audio while subtitles are off. Returns the function that ends it
   */
  start: () => () => void;
}

/** The player of a video that isn't there yet. */
const ABSENT_PLAYER: HlsPlayer = {
  start: () => () => undefined,
  shown: () => null,
  onChange: () => () => undefined,
  play: () => undefined,
  pause: () => undefined,
  seek: () => undefined,
  pickAudio: () => undefined,
  pickSubtitles: () => undefined,
  pickQuality: () => undefined,
};

/**
 * Returns the player of this video, which is null until it mounts. It can't tell its tracks without
 * hls.js, as in browsers that play HLS themselves, so those never connect.
 *
 * `lastPosition` returns the last position the video played, in seconds, or the one it starts at.
 */
export function createHlsPlayer(
  adapter: HlsJsAdapter | null,
  {mediaFileId, audioTracks, textTracks, qualities}: StreamChoices,
  lastPosition: () => number,
): HlsPlayer {
  if (adapter === null) {
    return ABSENT_PLAYER;
  }
  const listeners = new Set<() => void>();
  // Until the browser played the video by itself, or refused to, the video says it's paused
  let hasStarted = false;

  return {
    start: () =>
      listenToVideo(adapter, qualities, () => {
        // By `canplaythrough`, the browser played the video by itself, or refused to
        hasStarted ||= !adapter.paused || adapter.readyState >= HTMLMediaElement.HAVE_ENOUGH_DATA;
        keepForcedSubtitles(adapter, audioTracks);
        for (const listener of listeners) {
          listener();
        }
      }),
    shown: () => {
      const tracks = playingTracks(adapter, audioTracks);
      if (tracks === null || !hasStarted) {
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
        // Without those that this browser can't play, and the copies of the Original
        qualities: qualities.filter(({name}) => levelIndex(adapter, name) !== -1),
      };
    },
    onChange: listener => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    play: () => {
      // The browser can refuse, and the video then stays paused
      adapter.play().catch(() => undefined);
    },
    pause: () => {
      adapter.pause();
    },
    seek: positionSeconds => {
      adapter.currentTime = positionSeconds;
    },
    pickAudio: trackId => {
      pickAudio(adapter, trackId);
    },
    pickSubtitles: trackId => {
      pickSubtitles(adapter, trackId);
    },
    pickQuality: name => {
      pickQuality(adapter, name);
    },
  };
}

/** Calls back at each event that can change what the video shows. Returns the function that ends it. */
function listenToVideo(
  adapter: HlsJsAdapter,
  qualities: readonly QualityChoice[],
  onEvent: () => void,
): () => void {
  adapter.addEventListener('canplaythrough', onEvent);
  for (const event of CHANGE_EVENTS) {
    adapter.addEventListener(event, onEvent);
  }
  const {textTracks} = adapter;
  textTracks?.addEventListener('change', onEvent);
  const unfollowEngine = followEngine(adapter, engine => {
    // Video.js only has them once hls.js exists
    const {videoRenditions} = adapter;
    videoRenditions?.addEventListener('change', onEvent);
    const handleManifestParsed = () => {
      removeDuplicateQualities(engine, qualities);
    };
    engine.on(Hls.Events.AUDIO_TRACK_SWITCHING, onEvent);
    engine.on(Hls.Events.MANIFEST_PARSED, handleManifestParsed);
    // It can have parsed it already
    removeDuplicateQualities(engine, qualities);
    return () => {
      videoRenditions?.removeEventListener('change', onEvent);
      engine.off(Hls.Events.AUDIO_TRACK_SWITCHING, onEvent);
      engine.off(Hls.Events.MANIFEST_PARSED, handleManifestParsed);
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
function playingPlaylists(adapter: HlsJsAdapter) {
  const {engine} = adapter;
  if (engine === null || adapter.readyState < HTMLMediaElement.HAVE_METADATA) {
    return null;
  }

  // hls.js stays on the last subtitles once Video.js hides them, and for an instant as others show
  const shownTrack = Array.from(adapter.textTracks ?? []).find(track => track.mode === 'showing');
  return {
    audio: engine.audioTracks[engine.audioTrack],
    subtitles: engine.subtitleTracks.find(track => track.name === shownTrack?.label),
    // Also of captions inside the video, which have no playlist
    shownName: shownTrack?.label ?? null,
  };
}

/** Returns the tracks that play, or null while it can't tell. Subtitles are off while forced ones show. */
function playingTracks(
  adapter: HlsJsAdapter,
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

function pickAudio({engine}: HlsJsAdapter, trackId: string): void {
  const index = engine?.audioTracks.findIndex(({url}) => playlistName(url) === trackId) ?? -1;
  if (engine !== null && index !== -1) {
    engine.audioTrack = index;
  }
}

function pickSubtitles(adapter: HlsJsAdapter, trackId: string | null): void {
  // Null isn't looked for: it's also the name of a track without a playlist
  const picked =
    trackId === null
      ? null
      : adapter.engine?.subtitleTracks.find(({url}) => playlistName(url) === trackId);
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
  const subtitles = playing.shownName;
  const wanted = subtitlesToShow(audioTracks, {audio: playing.audio?.name ?? null, subtitles});
  if (wanted !== subtitles) {
    showSubtitles(adapter, wanted);
  }
}

/** Shows the subtitles with this name, which no others have, or none. */
function showSubtitles(adapter: HlsJsAdapter, name: string | null): void {
  // Video.js then has hls.js load the ones that show
  for (const textTrack of adapter.textTracks ?? []) {
    if (textTrack.kind === 'subtitles' || textTrack.kind === 'captions') {
      textTrack.mode = textTrack.label === name ? 'showing' : 'disabled';
    }
  }
}

/**
 * Removes the re-encoded copies of an Original that this browser plays, so that neither the Player's menu
 * nor the Remote offers one Definition twice.
 */
function removeDuplicateQualities(engine: Hls, qualities: readonly QualityChoice[]): void {
  const levels: StreamQualityLevel[] = engine.levels.map(level => ({
    url: level.url[0],
    hasKnownCodec: level.videoCodec !== undefined && level.videoCodec !== '',
  }));
  for (const index of duplicateQualityIndices(levels, qualities)) {
    engine.removeLevel(index);
  }
}

/** Returns where hls.js has the Quality with this name among its levels, or -1 without it. */
function levelIndex(adapter: HlsJsAdapter, name: string): number {
  return adapter.engine?.levels.findIndex(({url}) => playlistName(url[0]) === name) ?? -1;
}

/** Plays the Quality with this name, if the video has it, or picks one itself for null. */
function pickQuality(adapter: HlsJsAdapter, name: string | null): void {
  const renditions = adapter.videoRenditions;
  if (renditions === undefined) {
    return;
  }
  // Through Video.js, whose menu shows it too: it names each one after its level, and has -1 for Auto
  const level = name === null ? -1 : levelIndex(adapter, name);
  const index = Array.from(renditions).findIndex(({id}) => id === String(level));
  if (name === null || index !== -1) {
    renditions.selectedIndex = index;
  }
}
