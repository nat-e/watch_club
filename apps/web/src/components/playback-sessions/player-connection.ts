/**
 * The link between a Player of this browser and the User's Remote: it tells the server what the Player
 * shows, and has it follow what they do on the Remote. The Player plays as well without it.
 */
import {useQueryClient} from '@tanstack/react-query';
import type {HlsJsAdapter} from '@videojs/react/media/hlsjs-video';
import type {PlayerMessage, PlayerReport, RemoteCommand} from '@watchclub/api';
import type {PlayerPlayback} from '@watchclub/core/playback/player';
import {playlistName} from '@watchclub/core/playback/qualities';
import type {CastingPlayer} from '@watchclub/core/playback-sessions/casting';
import {forgetClosedPlayer} from '@watchclub/core/playback-sessions/playback-session';
import Hls from 'hls.js';
import type {TFunction} from 'i18next';
import {useEffect, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {parseBrowserName} from '@/lib/browser-name';
import {connectScreen, type ScreenConnection} from '@/lib/screen-connection';

/** The Player as the Remote controls it. */
export interface ControlledPlayer extends CastingPlayer {
  mediaFileId: string;
  seek: (positionSeconds: number) => void;
  pickAudio: (trackId: string) => void;
  /** Null turns them off */
  pickSubtitles: (trackId: string | null) => void;
  /** Moves the Player to another Media File, such as one of Up next */
  openMediaFile: (mediaFileId: string) => void;
}

/** The connection of a Player, which stays the same from one Media File to the next. */
export interface PlayerConnection {
  /** Has the commands go to this player, and `report` read it, in place of the last one */
  control: (player: ControlledPlayer) => void;
  /**
   * Tells the server what the Player shows now. The first time, it connects. It does nothing while
   * the Player can't tell its tracks: until the video loads, or for good without hls.js
   */
  report: () => void;
  /** Takes the Player off the Remote, until its next report */
  close: () => void;
}

/** Returns the connection of the Player with this ID, whose browser has this name. */
export function createPlayerConnection(screenId: string, screenName: string): PlayerConnection {
  let player: ControlledPlayer | null = null;
  let connection: ScreenConnection<PlayerReport> | null = null;
  // Once another Screen has the Playback Session, or this browser signed out
  let isStopped = false;

  function readReport(): PlayerReport | null {
    const shown = player?.snapshot();
    if (player === null || !shown?.tracks) {
      return null;
    }
    return {
      kind: 'shown',
      // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
      screen_name: screenName,
      shown: {
        media_file_id: player.mediaFileId,
        position_seconds: shown.positionSeconds,
        is_paused: shown.isPaused,
        tracks: shown.tracks,
        quality: shown.quality,
      },
      // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
    };
  }

  function report() {
    const latest = readReport();
    if (latest === null || isStopped) {
      return;
    }
    // While it connects, it drops the report, and `onConnected` reads a new one
    connection ??= connectScreen<Exclude<PlayerMessage, {kind: 'ping'}>, PlayerReport>(
      window.location.origin,
      `/api/player?screen_id=${screenId}`,
      {
        onConnected: report,
        onInstruction: instruction => {
          if (instruction.kind === 'stop') {
            isStopped = true;
          } else if (player !== null) {
            followCommand(player, instruction.command);
          }
        },
      },
    );
    connection.send(latest);
  }

  return {
    control: controlledPlayer => {
      player = controlledPlayer;
    },
    report,
    close: () => {
      connection?.close();
      connection = null;
    },
  };
}

function followCommand(player: ControlledPlayer, command: RemoteCommand): void {
  switch (command.kind) {
    case 'play':
      player.play();
      break;
    case 'pause':
      player.pause();
      break;
    case 'seek':
      player.seek(command.position_seconds);
      break;
    case 'play_media_file':
      player.openMediaFile(command.media_file_id);
      break;
    case 'pick_audio':
      player.pickAudio(command.track_id);
      break;
    case 'pick_subtitles':
      player.pickSubtitles(command.track_id);
      break;
    case 'pick_quality':
    case 'stop_casting':
      // Only for TVs: the server refuses them for a Player
      break;
  }
}

/** Returns the connection of the Player, until the calling component unmounts. */
export function usePlayerConnection({screenId, status}: PlayerPlayback): PlayerConnection {
  const {t} = useTranslation('core');
  const queryClient = useQueryClient();
  const [connection] = useState(() => createPlayerConnection(screenId, thisBrowserName(t)));
  // It stays open while the next Media File loads, so that the Remote doesn't leave and come back
  const canPlay = status === 'ready' || status === 'loading';

  useEffect(() => {
    if (!canPlay) {
      connection.close();
    }
  }, [connection, canPlay]);

  useEffect(
    () => () => {
      connection.close();
      forgetClosedPlayer(queryClient, screenId);
    },
    [connection, queryClient, screenId],
  );

  return connection;
}

/** Returns the name of this browser on the Remote, such as "Chrome on Mac". */
function thisBrowserName(t: TFunction<'core'>): string {
  const {browser, system} = parseBrowserName(navigator.userAgent, navigator.maxTouchPoints > 1);
  const browserName = browser ?? t($ => $.core.remote.unknownBrowser);
  return system === null
    ? browserName
    : t($ => $.core.remote.browserOnSystem, {browser: browserName, system});
}

/**
 * Has the Remote control the video of a Media File, and show it each time it plays, pauses, seeks or
 * changes tracks. In between, the Remote moves its position on by itself.
 */
export function useRemoteControl(
  connection: PlayerConnection,
  adapter: HlsJsAdapter | null,
  player: CastingPlayer,
  mediaFileId: string,
  openMediaFile: (mediaFileId: string) => void,
): void {
  // The video that moved to where it starts. Until then, it says it's at 0
  const [started] = useState<{adapter: HlsJsAdapter | null}>({adapter: null});

  // At each render, as the player reads what the last one drew
  useEffect(() => {
    connection.control({
      ...player,
      snapshot: () => {
        const shown = player.snapshot();
        return adapter !== null && adapter === started.adapter
          ? {...shown, positionSeconds: adapter.currentTime}
          : shown;
      },
      mediaFileId,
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
    });
  });

  useEffect(() => {
    if (adapter === null) {
      return;
    }

    const {report} = connection;
    const reportStarted = () => {
      started.adapter = adapter;
      report();
    };
    // Only then does the browser play the video by itself, or refuse to: until it does, the video says
    // it's paused
    const reportLoaded = () => {
      // hls.js didn't exist yet as this effect ran
      adapter.engine?.on(Hls.Events.AUDIO_TRACK_SWITCHING, report);
      report();
    };
    adapter.addEventListener('canplaythrough', reportLoaded, {once: true});
    adapter.addEventListener('playing', reportStarted);
    adapter.addEventListener('seeked', reportStarted);
    adapter.addEventListener('pause', report);
    const {textTracks} = adapter;
    textTracks?.addEventListener('change', report);

    return () => {
      adapter.engine?.off(Hls.Events.AUDIO_TRACK_SWITCHING, report);
      adapter.removeEventListener('canplaythrough', reportLoaded);
      adapter.removeEventListener('playing', reportStarted);
      adapter.removeEventListener('seeked', reportStarted);
      adapter.removeEventListener('pause', report);
      textTracks?.removeEventListener('change', report);
    };
  }, [connection, adapter, started]);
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
  const picked = adapter?.engine?.subtitleTracks.find(({url}) => playlistName(url) === trackId);
  if (trackId !== null && picked === undefined) {
    return;
  }
  // Each has a name of its own. Video.js then has hls.js load the one that shows
  for (const textTrack of adapter?.textTracks ?? []) {
    if (textTrack.kind === 'subtitles' || textTrack.kind === 'captions') {
      textTrack.mode = textTrack.label === picked?.name ? 'showing' : 'disabled';
    }
  }
}
