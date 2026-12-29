/**
 * The Playback Session: what the User is watching now, on one Screen at a time. Each Player plays
 * through it: it's a Screen, until the User plays on another one.
 */
import {
  mutationOptions,
  type QueryClient,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from '@tanstack/react-query';
import {
  client,
  getPlaybackSessionOptions,
  hasCode,
  type LastPlaying,
  openMediaFile,
  type Playback,
  play,
  type Screen,
  type StartFrom,
} from '@watchclub/api';
import {useCallback, useEffect, useEffectEvent, useRef, useState} from 'react';
import {
  connectScreen,
  lastPlaying,
  type OpenCommand,
  type ScreenCredentials,
  type ScreenLink,
} from './screen';

/**
 * The query of the User's connected Screen and what it plays, or null without one. The changes stream
 * says when it's old.
 */
export const playbackSessionQuery = queryOptions({
  ...getPlaybackSessionOptions(),
  staleTime: Number.POSITIVE_INFINITY,
});

/** Returns the User's connected Screen, where Play plays and which the Remote controls, or null without one. */
export function useActiveScreen(): Screen | null {
  const {data: screen} = useQuery({
    ...playbackSessionQuery,
    select: session => session?.screen ?? null,
  });
  return screen ?? null;
}

/**
 * Forgets this Screen as its Player closes, so that the page under it doesn't offer to control it. The
 * changes stream then says that it's gone.
 */
function forgetClosedScreen(queryClient: QueryClient, screenId: string): void {
  const {queryKey} = playbackSessionQuery;
  if (queryClient.getQueryData(queryKey)?.screen.id === screenId) {
    // An answer on its way may still have it
    void queryClient.cancelQueries({queryKey});
    queryClient.setQueryData(queryKey, null);
  }
}

/** Reloads the User's Playback Session. */
export async function reloadPlaybackSession(queryClient: QueryClient): Promise<void> {
  await queryClient.invalidateQueries({queryKey: playbackSessionQuery.queryKey});
}

/** A Media File that the User pressed Play on, or Watch here when it takes over from another Screen. */
interface PressedPlay {
  kind: 'pressedPlay';
  mediaFileId: string;
  /** The second to start at, or null for the one that the API says */
  startAt: number | null;
  screen: Screen;
  takesOver: boolean;
}

/** The place in a Media File that the Player moves to. */
interface Destination {
  mediaFileId: string;
  startFrom: StartFrom;
  /** The second to start at, or null for the one that the API says */
  startAt: number | null;
}

/** A move of the Screen to another Media File, by itself, or as a command told it to. */
interface Move extends Destination {
  kind: 'moves';
  credentials: ScreenCredentials;
  /** The Media File that the Screen played before, or null when it didn't load */
  lastPlaying: LastPlaying | null;
}

/** The Screen that plays a Media File: this one, or the one that's already connected. */
type PlayOutcome =
  {kind: 'here'; playback: Playback; credentials: ScreenCredentials} | {kind: 'onActiveScreen'};

/** The mutation that plays a Media File on this Screen, or on the one that's already connected. */
const playMediaFileMutation = mutationOptions({
  mutationFn: async (toPlay: PressedPlay | Move): Promise<PlayOutcome> => {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    if (toPlay.kind === 'moves') {
      const {mediaFileId, credentials, startFrom} = toPlay;
      const {data: playback} = await openMediaFile({
        baseUrl: credentials.instanceUrl,
        auth: credentials.token,
        body: {
          media_file_id: mediaFileId,
          start_from: startFrom,
          last_playing: toPlay.lastPlaying,
        },
        throwOnError: true,
      });
      return {kind: 'here', playback, credentials};
    }

    const {mediaFileId, screen, takesOver} = toPlay;
    // Before the answer, as the app can sign in to another Instance meanwhile
    const instanceUrl = currentInstanceUrl();
    const {data: answer} = await play({
      baseUrl: instanceUrl,
      body: {screen, media_file_id: mediaFileId, take_over: takesOver},
      throwOnError: true,
    });
    return answer.kind === 'here'
      ? {
          kind: 'here',
          playback: answer.playback,
          credentials: {instanceUrl, token: answer.screen_token},
        }
      : {kind: 'onActiveScreen'};
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  },
  // Fails at once when the device is offline, rather than play once it's back
  networkMode: 'always',
  onSuccess: async ({kind}, _toPlay, _onMutateResult, {client}) => {
    if (kind === 'onActiveScreen') {
      // First, so that the Remote opens on that Screen
      await reloadPlaybackSession(client);
    }
  },
});

/** Returns the address of the Instance that the app is signed in to now: in the web app, its own. */
function currentInstanceUrl(): string {
  return client.getConfig().baseUrl ?? window.location.origin;
}

/** The Playback Session of a Player that has it, whose Screen is this one. */
export interface PlayingScreen {
  id: string;
  /** Signs what the Screen asks: see `createPositionReporter` */
  credentials: ScreenCredentials;
  link: ScreenLink;
  /** Stops the Player for good, as another Screen has the session: call it when the API says so */
  loseSession: () => void;
  /**
   * Says whether a TV is taking over from the Player, which then opens the Remote as it loses the session
   */
  setIsCasting: (isCasting: boolean) => void;
}

/** The state of a Media File that a Player plays. */
type PlayedMediaFile =
  | {status: 'loading'}
  | {status: 'failed'; error: unknown}
  | {
      status: 'playing';
      playback: Playback;
      /** The second it starts at */
      startAt: number;
      screen: PlayingScreen;
    }
  /** Another Screen plays it, which the Remote controls: the one that was already connected, or the TV this
   * Player cast to */
  | {status: 'onActiveScreen'}
  /** The User played on another Screen since, so this one stops */
  | {status: 'playingElsewhere'};

/** The way the User opened a Player, and the moves it leaves to the app. */
interface PlayerOpening {
  /** The Screen that this app is */
  screen: Screen;
  /** Whether to play here even when another Screen is connected, which then stops */
  takesOver: boolean;
  /** The second to start the first Media File at, rather than where the User stopped */
  startAt?: number;
  /** Opens another Media File in the Player */
  openMediaFile: (mediaFileId: string) => void;
  /** Leaves the Player, as the User stopped it from the Remote */
  close: () => void;
}

/**
 * Plays the Media File on this Screen, or on the one that's already connected, and returns what became
 * of it. `mediaFileId` then changes as the Player moves to another one, which `move` opens.
 *
 * Playing is a mutation, sent once for each Media File, and never again by itself. A Screen that lost the
 * session can't get it back: only the User's Play can.
 */
export function usePlayMediaFile(
  mediaFileId: string,
  opening: PlayerOpening,
): {
  played: PlayedMediaFile;
  /** Moves the Player to the beginning of another Media File, which goes on in the languages of this one */
  move: (mediaFileId: string) => void;
} {
  const queryClient = useQueryClient();
  const {id: screenId} = opening.screen;
  const {mutate, ...play} = useMutation(playMediaFileMutation);
  const [credentials, setCredentials] = useState<ScreenCredentials | null>(null);
  const [link, setLink] = useState<ScreenLink | null>(null);
  const [lostStatus, setLostStatus] = useState<'onActiveScreen' | 'playingElsewhere' | null>(null);
  const isCasting = useRef(false);
  const hasLostSession = useRef(false);
  // The next move, until the app opened its Media File
  const nextMove = useRef<Move | null>(null);

  // Until the effect runs, the mutation still has the answer about the last Media File
  const isAboutThisFile = play.variables?.mediaFileId === mediaFileId;
  const outcome = isAboutThisFile ? play.data : undefined;

  const loseSession = useCallback(() => {
    hasLostSession.current = true;
    void reloadPlaybackSession(queryClient);
    setLostStatus(last => last ?? (isCasting.current ? 'onActiveScreen' : 'playingElsewhere'));
  }, [queryClient]);
  const setIsCasting = useCallback((isCastingNow: boolean) => {
    isCasting.current = isCastingNow;
  }, []);

  const moveTo = (destination: Destination) => {
    // It has them since the first Media File plays, and nothing moves it before
    if (credentials !== null) {
      nextMove.current = {
        ...destination,
        kind: 'moves',
        credentials,
        lastPlaying: readLastPlaying(),
      };
      opening.openMediaFile(destination.mediaFileId);
    }
  };

  // Returns what the Player plays, for the next Media File to go on in its languages
  const readLastPlaying = (): LastPlaying | null => {
    const shown = link?.shown() ?? null;
    if (shown !== null) {
      return lastPlaying(shown);
    }
    // Without the video, as when the User moves on before it loads, it's on the tracks it starts on
    return outcome?.kind === 'here'
      ? // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
        {media_file_id: mediaFileId, tracks: outcome.playback.starting_tracks}
      : null;
  };

  // Out of the effect's dependencies: only another Media File plays, and a new function doesn't play the
  // same one again
  const playNow = useEffectEvent(() => {
    const move = nextMove.current;
    nextMove.current = null;
    // A cast is of the last Media File: the TV no longer takes over from this one
    isCasting.current = false;
    if (move?.mediaFileId !== mediaFileId) {
      const {screen, takesOver, startAt = null} = opening;
      mutate(
        {kind: 'pressedPlay', mediaFileId, startAt, screen, takesOver},
        {
          onSuccess: played => {
            if (played.kind === 'here') {
              setCredentials(played.credentials);
            }
          },
        },
      );
      return;
    }

    mutate(move, {
      onError: error => {
        if (hasCode(error, 'playing_elsewhere')) {
          loseSession();
        } else {
          // Nothing plays anymore, which the Remote would still show
          link?.close();
        }
      },
    });
  });
  // biome-ignore lint/correctness/useExhaustiveDependencies: once for each Media File
  useEffect(() => {
    // Not twice when StrictMode runs effects twice at once: the second Play would find that this Screen
    // already took over, and start where the User last stopped
    let isCurrent = true;
    queueMicrotask(() => {
      if (isCurrent) {
        playNow();
      }
    });
    return () => {
      isCurrent = false;
    };
  }, [mediaFileId]);

  const openCommanded = useEffectEvent((command: OpenCommand) => {
    // It already plays it, as when the User presses twice
    if (command.media_file_id === mediaFileId) {
      return;
    }
    const {position_seconds: position} = command;
    moveTo({
      mediaFileId: command.media_file_id,
      startFrom: position === null ? 'last_position' : 'beginning',
      startAt: position,
    });
  });
  const closeStopped = useEffectEvent(() => {
    opening.close();
  });
  useEffect(() => {
    if (credentials === null) {
      return;
    }
    const openedLink = connectScreen({
      credentials,
      onOpen: command => {
        openCommanded(command);
      },
      onStop: () => {
        closeStopped();
      },
      onReleased: loseSession,
    });
    setLink(openedLink);
    return () => {
      openedLink.close();
      // Another one has it, even with this ID, as a duplicated tab does
      if (!hasLostSession.current) {
        forgetClosedScreen(queryClient, screenId);
      }
    };
  }, [credentials, loseSession, queryClient, screenId]);

  // A request can say it first, when the socket is blocked
  const isLost = lostStatus !== null;
  useEffect(() => {
    if (isLost) {
      link?.close();
    }
  }, [isLost, link]);

  const readPlayed = (): PlayedMediaFile => {
    if (lostStatus !== null) {
      return {status: lostStatus};
    }
    if (isAboutThisFile && play.isError) {
      return {status: 'failed', error: play.error};
    }
    if (outcome?.kind === 'onActiveScreen') {
      return {status: 'onActiveScreen'};
    }
    if (outcome === undefined || credentials === null || link === null) {
      return {status: 'loading'};
    }
    const {playback} = outcome;
    return {
      status: 'playing',
      playback,
      startAt: play.variables?.startAt ?? playback.start_seconds,
      screen: {id: screenId, credentials, link, loseSession, setIsCasting},
    };
  };

  return {
    played: readPlayed(),
    move: nextMediaFileId => {
      moveTo({mediaFileId: nextMediaFileId, startFrom: 'beginning', startAt: null});
    },
  };
}

/**
 * Returns a new Screen's ID, a random UUID. It only tells a User's own Screens apart, so it doesn't need
 * `crypto.randomUUID`, which browsers leave out without HTTPS, and React Native altogether.
 */
export function createScreenId(): string {
  return 'xxxxxxxx-xxxx-4xxx-8xxx-xxxxxxxxxxxx'.replaceAll('x', () =>
    Math.floor(Math.random() * 16).toString(16),
  );
}
