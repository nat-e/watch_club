/**
 * The link between a Player of this browser and the User's Remote: it tells the server what the Player
 * shows, and has it follow what they do on the Remote. The Player plays as well without it.
 */
import {useQueryClient} from '@tanstack/react-query';
import type {HlsJsAdapter} from '@videojs/react/media/hlsjs-video';
import type {PlayerMessage, PlayerReport, RemoteCommand} from '@watchclub/api';
import type {PlayerPlayback} from '@watchclub/core/playback/player';
import {forgetClosedPlayer} from '@watchclub/core/playback-sessions/playback-session';
import Hls from 'hls.js';
import type {TFunction} from 'i18next';
import {useEffect, useState} from 'react';
import {useTranslation} from 'react-i18next';
import type {ControlledPlayer} from '@/components/playback/controlled-player';
import {followEngine} from '@/components/playback/hls-engine';
import {parseBrowserName} from '@/lib/browser-name';
import {connectScreen, type ScreenConnection} from '@/lib/screen-connection';

/** The connection of a Player, which stays the same from one Media File to the next. */
export interface PlayerConnection {
  /** Sends the commands to this player, and has `report` read it, in place of the last one */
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
    connection ??= connectScreen<PlayerMessage, PlayerReport>(
      window.location.origin,
      `/api/player?screen_id=${screenId}`,
      {
        onConnected: report,
        onInstruction: ({command}) => {
          if (player !== null) {
            followCommand(player, command);
          }
        },
        onStopped: () => {
          isStopped = true;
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
 * Has the Remote control the Player, and show it each time its video plays, pauses, seeks or changes
 * tracks. In between, the Remote moves its position on by itself.
 */
export function useRemoteControl(
  connection: PlayerConnection,
  adapter: HlsJsAdapter | null,
  player: ControlledPlayer,
): void {
  // At each render, as the player reads what the last one drew
  useEffect(() => {
    connection.control(player);
  });

  useEffect(
    () => (adapter === null ? undefined : onPlayerChange(adapter, connection.report)),
    [connection, adapter],
  );
}

/**
 * Calls `onChange` once the video can play, then each time it plays, pauses, seeks or changes tracks.
 * Returns the function that ends it.
 */
export function onPlayerChange(adapter: HlsJsAdapter, onChange: () => void): () => void {
  // By `canplaythrough`, the browser played the video by itself, or refused to: until then, the video
  // says it's paused
  adapter.addEventListener('canplaythrough', onChange, {once: true});
  adapter.addEventListener('playing', onChange);
  adapter.addEventListener('seeked', onChange);
  adapter.addEventListener('pause', onChange);
  const {textTracks} = adapter;
  textTracks?.addEventListener('change', onChange);
  const unfollowEngine = followEngine(adapter, engine => {
    engine.on(Hls.Events.AUDIO_TRACK_SWITCHING, onChange);
    return () => {
      engine.off(Hls.Events.AUDIO_TRACK_SWITCHING, onChange);
    };
  });

  return () => {
    adapter.removeEventListener('canplaythrough', onChange);
    adapter.removeEventListener('playing', onChange);
    adapter.removeEventListener('seeked', onChange);
    adapter.removeEventListener('pause', onChange);
    textTracks?.removeEventListener('change', onChange);
    unfollowEngine();
  };
}
