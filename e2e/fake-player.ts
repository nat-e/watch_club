/**
 * A Player that the Instance Administrator opened in a browser, on another of their devices. It talks
 * to the test stack's server as the web Player does, but plays no video: it only says what it's told
 * to do, at the position it's told to be at. It's there for the tests of every target.
 */
import {hasProperty, openPlayer} from './api.ts';
import type {BrowserPlay} from './fixtures.ts';
import {WORKTREE} from './worktree.ts';

/** A connected Player. */
export interface FakePlayer {
  /** Returns whether the server told it to stop, as once the User plays on another device */
  hasStopped: () => boolean;
  disconnect: () => void;
}

/** Plays the Episode in a new Player, and resolves once the Remote can control it. */
export async function playInFakePlayer({
  browserName,
  tvShowTmdbId,
  episodeNumber,
  positionSeconds: startSeconds,
}: BrowserPlay): Promise<FakePlayer> {
  const player = await openPlayer(tvShowTmdbId, episodeNumber);
  const url = new URL(`/api/player?screen_id=${player.screenId}`, WORKTREE.apiUrl);
  url.protocol = 'ws:';
  // A browser sends its session cookie instead. Node.js takes headers, which the types, a browser's,
  // leave out
  const headers = {authorization: `Bearer ${player.token}`};
  const socket: WebSocket = Reflect.construct(WebSocket, [url, {headers}]);

  let {mediaFileId}: {mediaFileId: unknown} = player;
  let positionSeconds: unknown = startSeconds;
  let isPaused = false;
  let hasStopped = false;

  function report() {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    const shown = {
      media_file_id: mediaFileId,
      position_seconds: positionSeconds,
      is_paused: isPaused,
      tracks: null,
      quality: null,
    };
    socket.send(JSON.stringify({kind: 'shown', screen_name: browserName, shown}));
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  }

  function follow(command: unknown) {
    switch (hasProperty(command, 'kind') ? command.kind : undefined) {
      case 'play':
        isPaused = false;
        break;
      case 'pause':
        isPaused = true;
        break;
      case 'seek':
        positionSeconds = hasProperty(command, 'position_seconds') ? command.position_seconds : 0;
        break;
      case 'play_media_file':
        mediaFileId = hasProperty(command, 'media_file_id') ? command.media_file_id : undefined;
        positionSeconds = 0;
        isPaused = false;
        break;
      default:
        // It has no tracks to pick
        break;
    }
    report();
  }

  socket.onmessage = event => {
    const message: unknown = JSON.parse(String(event.data));
    switch (hasProperty(message, 'kind') ? message.kind : undefined) {
      case 'command':
        follow(hasProperty(message, 'command') ? message.command : undefined);
        break;
      case 'ping':
        socket.send(JSON.stringify({kind: 'pong'}));
        break;
      case 'stop':
        hasStopped = true;
        break;
      default:
        throw new Error(`the server sent the fake Player ${String(event.data)}`);
    }
  };
  await new Promise<void>((resolve, reject) => {
    socket.onopen = () => {
      resolve();
    };
    socket.onerror = () => {
      reject(new Error("the fake Player couldn't connect to the test stack's server"));
    };
  });
  report();

  return {
    hasStopped: () => hasStopped,
    disconnect: () => {
      socket.close();
    },
  };
}
