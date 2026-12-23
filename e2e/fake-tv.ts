/**
 * A TV that the Instance Administrator casts to from another of their devices. It talks to the test
 * stack's server as WatchClub's receiver page does, but plays no video: it only says what it's told
 * to do. Unlike the emulated TV of the web app, it's there for the tests of every target.
 */
import {hasProperty, prepareCast} from './api.ts';
import {WORKTREE} from './worktree.ts';

/** A connected TV. */
export interface FakeTv {
  disconnect: () => void;
}

/** Casts an Episode of season 1 of the TV Show with this TMDB ID to a new TV of this name. */
export async function castToFakeTv(
  tvName: string,
  tvShowTmdbId: string,
  episodeNumber: number,
): Promise<FakeTv> {
  const token = await prepareCast(tvName, tvShowTmdbId, episodeNumber);
  const url = new URL(`/api/tv?token=${encodeURIComponent(token)}`, WORKTREE.apiUrl);
  url.protocol = 'ws:';
  const socket = new WebSocket(url);

  let mediaFileId: unknown;
  let positionSeconds: unknown = 0;
  let isPaused: unknown = false;

  function follow(message: unknown) {
    switch (hasProperty(message, 'kind') ? message.kind : undefined) {
      case 'state': {
        const playback = hasProperty(message, 'playback') ? message.playback : undefined;
        mediaFileId = hasProperty(playback, 'media_file_id') ? playback.media_file_id : undefined;
        positionSeconds = hasProperty(playback, 'position_seconds') ? playback.position_seconds : 0;
        isPaused = hasProperty(playback, 'is_paused') ? playback.is_paused : false;
        break;
      }
      case 'play':
        isPaused = false;
        break;
      case 'pause':
        isPaused = true;
        break;
      case 'seek':
        positionSeconds = hasProperty(message, 'position_seconds') ? message.position_seconds : 0;
        break;
      case 'ping':
        socket.send(JSON.stringify({kind: 'pong'}));
        return;
      default:
        socket.close();
        return;
    }
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    const report = {
      kind: 'position',
      media_file_id: mediaFileId,
      position_seconds: positionSeconds,
      is_paused: isPaused,
    };
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
    socket.send(JSON.stringify(report));
  }

  await new Promise<void>((resolve, reject) => {
    socket.onmessage = event => {
      follow(JSON.parse(String(event.data)));
      // The server first says what to play, once the User is on this TV
      resolve();
    };
    socket.onerror = () => {
      reject(new Error("the fake TV couldn't connect to the test stack's server"));
    };
  });

  return {
    disconnect: () => {
      socket.close();
    },
  };
}
