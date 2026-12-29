/**
 * The TV's code: the Screen of a Chromecast. WatchClub's receiver page, `cast_receiver/index.html`,
 * which Google Cast opens on the TV, loads it from the Instance that casts, as one classic script at
 * `/assets/js/tv.js`. It defines `WatchClubTv`, with the two functions the page calls. Every Instance
 * shares the page: they, and the message they take, can't change.
 *
 * It plays what the server tells it to open, then moves on by itself, so the device that cast can be
 * turned off.
 */
import {
  hasCode,
  type LastPlaying,
  openMediaFile,
  type Playback,
  type StartFrom,
} from '@watchclub/api';
import type {CastMessage} from '@watchclub/core/playback-sessions/cast-app';
import {
  connectScreen,
  lastPlaying,
  type OpenCommand,
  type ScreenCredentials,
} from '@watchclub/core/playback-sessions/screen';
import {
  createPositionReporter,
  type PositionReporter,
} from '@watchclub/core/watch-progress/position-reporter';
import type {CastReceiverContext} from 'chromecast-caf-receiver/cast.framework';
import {createCafPlayer} from '@/tv/caf-player';

/** The time before the TV asks again for a Media File, when the server didn't answer. */
const RETRY_AFTER_MS = 5_000;

/** The most time that the TV stays open to save its last position. */
const LAST_SAVE_TIMEOUT_MS = 2_000;

/** Stops what `start` started, or null while nothing plays. */
let stopCurrent: (() => void) | null = null;

/** Plays what was cast, then what follows it, as the Remote asks, until it closes the page. */
export function start(context: CastReceiverContext, {origin, token}: CastMessage): void {
  // The page is on another origin than the Instance
  const credentials: ScreenCredentials = {instanceUrl: origin, token};

  let playback: Playback | null = null;
  let reporter: PositionReporter | null = null;
  // What it last showed, whose languages the next Media File goes on in
  let lastPlayed: LastPlaying | null = null;
  // Greater at each Media File to open, as the User can pick another one before the last one loads
  let openCount = 0;
  let isClosing = false;

  const player = createCafPlayer(context.getPlayerManager(), origin, {
    onEnded: positionSeconds => {
      reporter?.handleTimeUpdate(positionSeconds);
      void playNext();
    },
    onFailed: (error, isFatal) => {
      link.reportFailure(error, isFatal);
    },
  });
  const link = connectScreen({
    credentials,
    connectsAtOnce: true,
    onOpen: command => {
      void openCommanded(command);
    },
    onStop: () => {
      void close();
    },
    onReleased: () => {
      void close();
    },
  });

  let wasPaused = false;
  player.onChange(() => {
    const shown = player.shown();
    if (shown === null) {
      return;
    }
    lastPlayed = lastPlaying(shown);
    reporter?.handleTimeUpdate(shown.snapshot.position_seconds);
    const isPaused = shown.snapshot.is_paused;
    if (isPaused && !wasPaused) {
      void reporter?.savePosition();
    }
    wasPaused = isPaused;
  });
  link.control(player);

  function openCommanded(command: OpenCommand): Promise<void> {
    const {position_seconds: positionSeconds, tracks, quality} = command;
    if (quality !== null) {
      player.pickQuality(quality);
    }
    return open(command.media_file_id, {
      startFrom: positionSeconds === null ? 'last_position' : 'beginning',
      // The same Media File, to go on with its very same tracks
      // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
      after: tracks === null ? lastPlayed : {media_file_id: command.media_file_id, tracks},
      positionSeconds,
      isPaused: command.is_paused,
    });
  }

  /** Plays what follows the video that ended, or closes when nothing does. */
  async function playNext() {
    const nextId = playback?.next?.media_file_id ?? null;
    if (nextId === null) {
      await close();
      return;
    }
    await open(nextId, {
      startFrom: 'beginning',
      after: lastPlayed,
      positionSeconds: null,
      isPaused: false,
    });
  }

  /** Plays the Media File. It asks until the server answers, as the TV has nothing else to do. */
  async function open(
    mediaFileId: string,
    {
      startFrom,
      after,
      positionSeconds,
      isPaused,
    }: {
      startFrom: StartFrom;
      after: LastPlaying | null;
      /** Null for where the server says it starts */
      positionSeconds: number | null;
      isPaused: boolean;
    },
  ) {
    openCount += 1;
    const openNumber = openCount;
    void reporter?.savePosition();
    const answer = await askUntilAnswered(
      () =>
        openMediaFile({
          baseUrl: credentials.instanceUrl,
          auth: credentials.token,
          // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
          body: {media_file_id: mediaFileId, start_from: startFrom, last_playing: after},
          // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
        }),
      () => openNumber === openCount,
    );
    if (openNumber !== openCount) {
      return;
    }
    if (answer === null) {
      // Its file is gone, or this Screen lost the session
      await close();
      return;
    }

    playback = answer;
    const startAt = positionSeconds ?? answer.start_seconds;
    reporter = createPositionReporter(
      {
        credentials,
        mediaFileId,
        startAt,
        markers: answer.markers,
        keepalive: false,
      },
      () => {
        void close();
      },
    );
    player.load(answer, {positionSeconds: startAt, isPaused});
  }

  function leave() {
    // Nothing that's on its way opens
    openCount += 1;
    link.close();
    player.dispose();
  }

  /** Closes the page, once the last position is saved. */
  async function close() {
    if (isClosing) {
      return;
    }
    isClosing = true;
    leave();
    await Promise.race([reporter?.savePosition(), wait(LAST_SAVE_TIMEOUT_MS)]);
    context.stop();
  }

  stopCurrent = () => {
    leave();
    void reporter?.savePosition();
  };
}

/** Leaves the server, before another cast to this TV starts. */
export function stop(): void {
  stopCurrent?.();
  stopCurrent = null;
}

/** Returns what the Screen plays, or null when the server refuses. It asks again while it `isNeeded`. */
async function askUntilAnswered(
  ask: () => ReturnType<typeof openMediaFile<false>>,
  isNeeded: () => boolean,
): Promise<Playback | null> {
  while (isNeeded()) {
    const {data, error} = await ask();
    if (data !== undefined) {
      return data;
    }
    const isRefused =
      hasCode(error, 'not_found') ||
      hasCode(error, 'playing_elsewhere') ||
      hasCode(error, 'unauthorized');
    if (isRefused) {
      return null;
    }
    await wait(RETRY_AFTER_MS);
  }
  return null;
}

function wait(milliseconds: number): Promise<void> {
  return new Promise(resolve => {
    setTimeout(resolve, milliseconds);
  });
}
