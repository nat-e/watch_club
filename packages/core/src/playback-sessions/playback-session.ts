/**
 * The Playback Session: what the User is watching now, on one Screen at a time. Each Player plays
 * through it, and stops once the User plays in another one, or on a TV.
 */
import {
  mutationOptions,
  type QueryClient,
  queryOptions,
  useMutation,
  useQuery,
} from '@tanstack/react-query';
import {
  getPlaybackSessionOptions,
  type LastPlaying,
  type Playback,
  type PlaybackSession,
  playMutation,
  type ScreenPlayback,
} from '@watchclub/api';
import {useEffect, useEffectEvent, useRef, useState} from 'react';

/**
 * The query of the User's Playback Session, or null when they have none. The changes stream says
 * when it's old.
 */
export const playbackSessionQuery = queryOptions({
  ...getPlaybackSessionOptions(),
  staleTime: Number.POSITIVE_INFINITY,
});

/**
 * The query of what the Screen that the Remote controls plays, a TV or a Player in a browser, or null
 * without one.
 */
export const remotePlaybackQuery = queryOptions({
  ...playbackSessionQuery,
  select: remotePlayback,
});

/** Returns what the Screen that the Remote controls plays, or null without one. */
export function remotePlayback(session: PlaybackSession | null): ScreenPlayback | null {
  return session?.tv ?? session?.player ?? null;
}

/** Returns whether the Remote has a Screen to control. */
export function useHasRemote(): boolean {
  const {data: hasRemote} = useQuery({
    ...playbackSessionQuery,
    select: session => remotePlayback(session) !== null,
  });
  return hasRemote ?? false;
}

/** Returns whether the User is on a TV, where Play then plays. */
export function useIsOnTv(): boolean {
  const {data: isOnTv} = useQuery({
    ...playbackSessionQuery,
    select: session => session !== null && session.tv !== null,
  });
  return isOnTv ?? false;
}

/**
 * Forgets what a Player of this app shows as it closes, so that the page under it doesn't offer to
 * control it. The changes stream then says that it's gone.
 */
export function forgetClosedPlayer(queryClient: QueryClient, screenId: string): void {
  const {queryKey} = playbackSessionQuery;
  const session = queryClient.getQueryData(queryKey);
  if (session?.screen_id === screenId && session.player !== null) {
    // An answer on its way may still have it
    void queryClient.cancelQueries({queryKey});
    const withoutPlayer: PlaybackSession = {...session, player: null};
    queryClient.setQueryData(queryKey, withoutPlayer);
  }
}

/** Reloads the User's Playback Session. */
export async function reloadPlaybackSession(queryClient: QueryClient): Promise<void> {
  await queryClient.invalidateQueries({queryKey: playbackSessionQuery.queryKey});
}

/**
 * The mutation that plays a Media File in a Player, which takes the Playback Session from the User's
 * other Player.
 */
export const playMediaFileMutation = mutationOptions({
  ...playMutation(),
  // Fails at once when the device is offline, rather than play once it's back
  networkMode: 'always',
  // TanStack Query runs it before the mutation succeeds, so the Player never finds an answer from
  // before it played, whether it's in the cache or on its way, and the Remote opens on the TV
  onSuccess: async ({screen_id: playingScreenId}, {body}, _onMutateResult, {client}) => {
    const {queryKey} = playbackSessionQuery;
    await client.cancelQueries({queryKey});
    if (playingScreenId !== body.screen_id) {
      await reloadPlaybackSession(client);
      return;
    }

    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    const inThisPlayer: PlaybackSession = {screen_id: playingScreenId, tv: null, player: null};
    client.setQueryData(queryKey, inThisPlayer);
    // The User may have played elsewhere since, and the changes stream already said so
    void reloadPlaybackSession(client);
  },
});

/** The state of a Media File that a Player plays. */
export type PlayedMediaFile = {
  /** The Player's own ID, which it reports the position with */
  screenId: string;
} & (
  | {status: 'loading'}
  | {status: 'failed'; error: unknown}
  | {status: 'playing'; playback: Playback}
  /** The User is on a TV, which plays the Media File, or that this Player cast to */
  | {status: 'onTv'}
  /** The User played in another Player since, so this one stops */
  | {status: 'playingElsewhere'}
);

/**
 * Plays the Media File in this Player, or on the TV the User is on, and returns what became of it.
 * The Player stays the same Screen for as long as the calling component is mounted, whichever Media
 * File it moves to. The first one starts where the User stopped in it, and those it moves to at their
 * beginning.
 *
 * Playing takes the Playback Session from the User's other Player. It's then a mutation, sent once
 * for each Media File, and never again by itself: a Player that lost the session would take it back when
 * the device wakes up.
 *
 * `readLastPlaying` returns what the Player played before it moved, whose languages the Media File goes
 * on in, or null when it didn't move.
 */
export function usePlayMediaFile(
  mediaFileId: string,
  readLastPlaying?: () => LastPlaying | null,
): PlayedMediaFile {
  const [screenId] = useState(createScreenId);
  const {mutate, ...play} = useMutation(playMediaFileMutation);

  // The effect can run twice for the first Media File, as with StrictMode, which isn't a move. Once the
  // Player moved, going back to that one is a move too
  const startState = useRef({initialMediaFileId: mediaFileId, hasMoved: false});

  // Out of the effect's dependencies: a new function mustn't play the Media File again
  const readLastPlayingNow = useEffectEvent(() => readLastPlaying?.() ?? null);

  useEffect(() => {
    if (mediaFileId !== startState.current.initialMediaFileId) {
      startState.current.hasMoved = true;
    }
    mutate({
      body: {
        // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
        screen_id: screenId,
        media_file_id: mediaFileId,
        start_from: startState.current.hasMoved ? 'beginning' : 'last_position',
        last_playing: readLastPlayingNow(),
        // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
      },
    });
  }, [mutate, screenId, mediaFileId]);

  // Until the effect runs, the mutation still has the answer about the last Media File
  const isAboutThisFile = play.variables?.body.media_file_id === mediaFileId;
  const hasPlayed = isAboutThisFile && play.isSuccess;
  const {data: session} = useQuery(playbackSessionQuery);

  if (isAboutThisFile && play.isError) {
    return {screenId, status: 'failed', error: play.error};
  }
  if (!hasPlayed) {
    return {screenId, status: 'loading'};
  }
  if (play.data.screen_id !== screenId || session?.tv) {
    return {screenId, status: 'onTv'};
  }
  if (session?.screen_id !== screenId) {
    return {screenId, status: 'playingElsewhere'};
  }
  return {screenId, status: 'playing', playback: play.data.playback};
}

/**
 * Returns a new Screen's ID, a random UUID. It only tells a User's own Players apart, so it doesn't
 * need `crypto.randomUUID`, which browsers leave out without HTTPS, and React Native altogether.
 */
function createScreenId(): string {
  return 'xxxxxxxx-xxxx-4xxx-8xxx-xxxxxxxxxxxx'.replaceAll('x', () =>
    Math.floor(Math.random() * 16).toString(16),
  );
}
