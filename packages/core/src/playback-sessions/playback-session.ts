/**
 * The Playback Session: what the User is watching now, on one Screen at a time. Each Player plays
 * through it, and stops once the User plays in another one.
 */
import {
  mutationOptions,
  type QueryClient,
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

/**
 * The query of the User's Playback Session, or null when they have none. The changes stream says
 * when it's old.
 */
export const playbackSessionQuery = queryOptions({
  queryKey: getPlaybackSessionQueryKey(),
  // The generated one would ask the Instance's address in the key, which the mobile app only sets
  // once this module loaded
  queryFn: async ({signal}) => {
    const {data} = await getPlaybackSession({signal, throwOnError: true});
    return data;
  },
  staleTime: Number.POSITIVE_INFINITY,
});

/** Reloads the User's Playback Session. */
export async function reloadPlaybackSession(queryClient: QueryClient): Promise<void> {
  await queryClient.invalidateQueries({queryKey: playbackSessionQuery.queryKey});
}

/**
 * The mutation that plays a Media in a Player, which takes the Playback Session from the User's
 * other Player.
 */
export const playMediaMutation = mutationOptions({
  ...playMutation(),
  // Fails at once when the device is offline, rather than play once it's back
  networkMode: 'always',
  // TanStack Query runs it before the mutation succeeds, so the Player never finds an answer from
  // before it played, whether it's in the cache or on its way, and the Remote opens on the TV
  onSuccess: async ({screen}, {body}, _onMutateResult, {client}) => {
    const {queryKey} = playbackSessionQuery;
    await client.cancelQueries({queryKey});
    if (screen === 'tv') {
      await reloadPlaybackSession(client);
      return;
    }

    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    const inThisPlayer: PlaybackSession = {screen_id: body.screen_id, tv: null};
    client.setQueryData(queryKey, inThisPlayer);
    // The User may have played elsewhere since, and the changes stream already said so
    void reloadPlaybackSession(client);
  },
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
  /** The User plays on a TV, or played in another Player since, so this one stops */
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
  const {data: session} = useQuery(playbackSessionQuery);

  if (isAboutThisMedia && play.isError) {
    return {status: 'failed', error: play.error};
  }
  if (!hasPlayed) {
    return {status: 'loading'};
  }
  if (play.data.screen === 'tv' || session?.screen_id !== screenId) {
    return {status: 'playingElsewhere'};
  }
  return {status: 'playing', playback: play.data.playback, screenId};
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
