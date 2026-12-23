/**
 * The Playback Session: what the User is watching now, on one Screen at a time. Each Player plays
 * through it, and stops once the User plays in another one.
 */
import {
  mutationOptions,
  type QueryClient,
  type QueryKey,
  queryOptions,
  useMutation,
  useQuery,
} from '@tanstack/react-query';
import {
  getPlaybackSession,
  getPlaybackSessionQueryKey,
  type Playback,
  type PlaybackSession,
  playMutation,
} from '@watchclub/api';
import {useEffect, useState} from 'react';

/** Returns the queries to reload once the User's Playback Session moved to another Screen. */
export function queryKeysShowingPlaybackSession(): QueryKey[] {
  return [getPlaybackSessionQueryKey()];
}

/** Reloads what shows the User's Playback Session. */
export async function reloadPlaybackSession(queryClient: QueryClient): Promise<void> {
  await Promise.all(
    queryKeysShowingPlaybackSession().map(queryKey => queryClient.invalidateQueries({queryKey})),
  );
}

/**
 * Returns the query of the User's Playback Session, for the Player that plays the Media on this
 * Screen. Each Media played has its own, so that it can't find an answer from before it played.
 */
export function playbackSessionQuery(screenId: string, mediaId: string) {
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  const onThisScreen: PlaybackSession = {screen_id: screenId};
  return queryOptions({
    queryKey: [...getPlaybackSessionQueryKey(), screenId, mediaId],
    queryFn: async ({signal}) => {
      const {data} = await getPlaybackSession({signal, throwOnError: true});
      return data;
    },
    // On this Screen until the API answers, as the Player just played. A change that comes meanwhile
    // reads it again: without data, TanStack Query would keep the answer already on its way
    initialData: onThisScreen,
    initialDataUpdatedAt: 0,
    gcTime: 0,
  });
}

/**
 * The mutation that plays a Media in a Player, which takes the Playback Session from the User's
 * other Player.
 */
export const playMediaMutation = mutationOptions({
  ...playMutation(),
  // Fails at once when the device is offline, rather than play once it's back
  networkMode: 'always',
});

/** The state of a Media that a Player plays. */
export type PlayedMedia =
  | {status: 'loading'}
  | {status: 'failed'; error: unknown}
  | {
      status: 'playing';
      playback: Playback;
      /** The Player's own ID, which it reports the position with */
      screenId: string;
    }
  /** The User played in another Player since, so this one stops */
  | {status: 'playingElsewhere'};

/**
 * Plays the Media in this Player, and returns what became of it. The Player stays the same Screen
 * for as long as the calling component is mounted, whichever Media it moves to.
 *
 * Playing takes the Playback Session from the User's other Player. It's then a mutation, sent once
 * for each Media, and never again by itself: a Player that lost the session would take it back when
 * the device wakes up.
 */
export function usePlayMedia(mediaId: string): PlayedMedia {
  const [screenId] = useState(createScreenId);
  const {mutate, ...play} = useMutation(playMediaMutation);

  useEffect(() => {
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    mutate({body: {screen_id: screenId, media_id: mediaId}});
  }, [mutate, screenId, mediaId]);

  // Until the effect runs, the mutation still has the answer about the last Media
  const isAboutThisMedia = play.variables?.body.media_id === mediaId;
  const hasPlayed = isAboutThisMedia && play.isSuccess;
  const {data: session} = useQuery({
    ...playbackSessionQuery(screenId, mediaId),
    enabled: hasPlayed,
  });

  if (isAboutThisMedia && play.isError) {
    return {status: 'failed', error: play.error};
  }
  if (!hasPlayed) {
    return {status: 'loading'};
  }
  if (session?.screen_id !== screenId) {
    return {status: 'playingElsewhere'};
  }
  return {status: 'playing', playback: play.data.playback, screenId};
}

/**
 * Returns a new Screen's ID, a random UUID. It only tells a User's own Players apart, so it doesn't
 * need `crypto`, which browsers leave out of an Instance without HTTPS, and React Native out of
 * the app.
 */
function createScreenId(): string {
  return 'xxxxxxxx-xxxx-4xxx-8xxx-xxxxxxxxxxxx'.replaceAll('x', () =>
    Math.floor(Math.random() * 16).toString(16),
  );
}
