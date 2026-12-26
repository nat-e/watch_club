/**
 * The web Player's video as casting and the Remote control it: what it shows, and what they can have it
 * do, by the IDs that the server gives its tracks.
 */
import type {HlsJsAdapter} from '@videojs/react/media/hlsjs-video';
import {playlistName} from '@watchclub/core/playback/qualities';
import type {CastingPlayer, PlayingStreams} from '@watchclub/core/playback-sessions/casting';

/** The Player as the Remote controls it, which casts too. */
export interface ControlledPlayer extends CastingPlayer {
  mediaFileId: string;
  seek: (positionSeconds: number) => void;
  /** Does nothing when the video has no such track */
  pickAudio: (trackId: string) => void;
  /** Null turns them off. Does nothing when the video has no such track */
  pickSubtitles: (trackId: string | null) => void;
  /** Moves the Player to another Media File, such as one of Up next */
  openMediaFile: (mediaFileId: string) => void;
}

/** The Media File that the video plays, as the Player knows it. */
interface PlayedVideo {
  mediaFileId: string;
  /** Returns the last position the video played, in seconds, or the one it starts at until it plays */
  lastPosition: () => number;
  openMediaFile: (mediaFileId: string) => void;
}

/** Returns the Player whose video this is, or null while it has none, to control it. */
export function controlledPlayer(
  adapter: HlsJsAdapter | null,
  {mediaFileId, lastPosition, openMediaFile}: PlayedVideo,
): ControlledPlayer {
  return {
    mediaFileId,
    snapshot: () => ({
      positionSeconds: currentPosition(adapter) ?? lastPosition(),
      isPaused: adapter?.paused ?? true,
      ...playingStreams(adapter),
    }),
    pause: () => {
      adapter?.pause();
    },
    play: () => {
      // The browser can refuse, and the video then stays paused
      adapter?.play().catch(() => undefined);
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
    openMediaFile,
  };
}

/**
 * Returns where the video is, in seconds, or null until it's there: it says 0 until it moves to where
 * it starts, when it has no picture to show yet.
 */
function currentPosition(adapter: HlsJsAdapter | null): number | null {
  if (adapter === null) {
    return null;
  }
  const {currentTime, readyState} = adapter;
  return currentTime > 0 || readyState >= HTMLMediaElement.HAVE_CURRENT_DATA ? currentTime : null;
}

/**
 * Returns the tracks and the Quality that hls.js plays. It can't tell without hls.js, nor before the
 * video's metadata, as hls.js only picks the tracks once it has the playlists.
 */
export function playingStreams(adapter: HlsJsAdapter | null): PlayingStreams {
  const engine = adapter?.engine ?? null;
  if (adapter === null || engine === null || adapter.readyState < HTMLMediaElement.HAVE_METADATA) {
    return {tracks: null, quality: null};
  }

  // hls.js stays on the last subtitles once Video.js hides them, and for an instant as others show
  const shownTrack = Array.from(adapter.textTracks ?? []).find(track => track.mode === 'showing');
  const subtitles = engine.subtitleTracks.find(track => track.name === shownTrack?.label);
  return {
    tracks: {
      // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
      audio_track_id: playlistName(engine.audioTracks[engine.audioTrack]?.url),
      text_track_id: playlistName(subtitles?.url),
      // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
    },
    // No level for Auto, where hls.js gives -1
    quality: playlistName(engine.levels[engine.manualLevel]?.url[0]),
  };
}

/** Plays the Audio Track with this ID, if the video has it. */
function pickAudio(adapter: HlsJsAdapter | null, trackId: string): void {
  const engine = adapter?.engine ?? null;
  const index = engine?.audioTracks.findIndex(({url}) => playlistName(url) === trackId) ?? -1;
  if (engine !== null && index !== -1) {
    engine.audioTrack = index;
  }
}

/** Shows the Text Track with this ID, if the video has it, or none. */
function pickSubtitles(adapter: HlsJsAdapter | null, trackId: string | null): void {
  // Null isn't looked for: it's also the name of a track without a playlist
  const picked =
    trackId === null
      ? null
      : adapter?.engine?.subtitleTracks.find(({url}) => playlistName(url) === trackId);
  if (picked === undefined) {
    return;
  }

  // Each has a name of its own. Video.js then has hls.js load the one that shows
  for (const textTrack of adapter?.textTracks ?? []) {
    if (textTrack.kind === 'subtitles' || textTrack.kind === 'captions') {
      textTrack.mode = textTrack.label === picked?.name ? 'showing' : 'disabled';
    }
  }
}
