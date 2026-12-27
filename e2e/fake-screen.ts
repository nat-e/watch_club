/**
 * A Screen on another of a User's devices: a browser, a phone or a TV. It talks to the test stack's
 * server as WatchClub's own do, but plays no video: it only says that it did what it's told to, at the
 * position it's told to be at. It's there for the tests of every target.
 */
import {ADMIN, hasProperty, playOnNewScreen, type ScreenKind, savePosition, signIn} from './api.ts';
import {WORKTREE} from './worktree.ts';

/** An Episode to play on another Screen. */
export interface ScreenPlay {
  kind: ScreenKind;
  /** Such as "Chrome on Mac" or "Living Room" */
  screenName: string;
  /** The TMDB ID of its TV Show, whose season 1 it's in */
  tvShowTmdbId: string;
  episodeNumber: number;
  /** The second it plays from */
  positionSeconds: number;
}

/** A connected Screen. */
export interface FakeScreen {
  /** Returns whether the server told it to stop, as once the User plays on another device */
  hasStopped: () => boolean;
  disconnect: () => void;
}

/**
 * Plays the Episode on a new Screen of the Instance Administrator, or of the User whose session's token it
 * is, and resolves once the Remote can control it.
 */
export async function playOnFakeScreen(
  {kind, screenName, tvShowTmdbId, episodeNumber, positionSeconds: startSeconds}: ScreenPlay,
  token?: string,
): Promise<FakeScreen> {
  const played = await playOnNewScreen(
    tvShowTmdbId,
    episodeNumber,
    {kind, name: screenName},
    token ?? (await signIn(ADMIN)),
  );
  const url = new URL(`/api/screen?token=${played.screenToken}`, WORKTREE.apiUrl);
  url.protocol = 'ws:';
  const socket = new WebSocket(url);

  let {mediaFileId}: {mediaFileId: unknown} = played;
  let positionSeconds: unknown = startSeconds;
  let isPaused: unknown = false;
  let hasStopped = false;

  function report() {
    const shown = {
      kind: 'shown',
      // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
      snapshot: {
        media_file_id: mediaFileId,
        position_seconds: positionSeconds,
        is_paused: isPaused,
        tracks: {audio_track_id: null, text_track_id: null},
        quality: null,
      },
      audio_tracks: [],
      text_tracks: [],
      // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
      qualities: [],
    };
    socket.send(JSON.stringify(shown));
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
      case 'open':
        mediaFileId = hasProperty(command, 'media_file_id') ? command.media_file_id : undefined;
        positionSeconds =
          (hasProperty(command, 'position_seconds') ? command.position_seconds : null) ?? 0;
        isPaused = hasProperty(command, 'is_paused') ? command.is_paused : false;
        // As its video plays
        void savePosition(String(mediaFileId), /* seconds= */ 10, played.screenToken);
        break;
      case 'stop':
        hasStopped = true;
        return;
      default:
        // It has no tracks nor Qualities to pick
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
      case 'released':
        hasStopped = true;
        break;
      default:
        throw new Error(`the server sent the fake Screen ${String(event.data)}`);
    }
  };
  await new Promise<void>((resolve, reject) => {
    socket.onopen = () => {
      resolve();
    };
    socket.onerror = () => {
      reject(new Error("the fake Screen couldn't connect to the test stack's server"));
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
