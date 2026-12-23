import {
  MutationObserver,
  onlineManager,
  type QueryClient,
  QueryObserver,
} from '@tanstack/react-query';
import {client, type PlaybackSession} from '@watchclub/api';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {
  playbackSessionQuery,
  playMediaMutation,
  reloadPlaybackSession,
} from '../../src/playback-sessions/playback-session';
import {createQueryClient} from '../../src/query-client';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
const ON_THIS_PLAYER: PlaybackSession = {screen_id: 'this-player', tv: null};
const ON_ANOTHER_PLAYER: PlaybackSession = {screen_id: 'another-player', tv: null};
// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case

let queryClient: QueryClient;

beforeEach(() => {
  queryClient = createQueryClient();
});

afterEach(() => {
  queryClient.clear();
  vi.unstubAllGlobals();
  onlineManager.setOnline(true);
});

/** Answers a request that waits for it. */
type Answer = (response: Response) => void;

/** The requests that wait for the API's answer, in the order they came. */
let plays: Answer[];
let reads: Answer[];

/** Plays in this Player, which reads the Playback Session until the test ends. */
function playInThisPlayer() {
  plays = [];
  reads = [];
  vi.stubGlobal(
    'fetch',
    (request: Request) =>
      new Promise<Response>(resolve => {
        (request.method === 'PUT' ? plays : reads).push(resolve);
      }),
  );
  const session = new QueryObserver(queryClient, playbackSessionQuery);
  session.subscribe(() => undefined);
  const play = new MutationObserver(queryClient, playMediaMutation);
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  const played = play.mutate({body: {screen_id: 'this-player', media_id: 'media'}});
  return {played, readSession: () => session.getCurrentResult().data};
}

describe('playMediaMutation', () => {
  it('forgets the answers from before the Player played, also the one on its way', async () => {
    queryClient.setQueryData(playbackSessionQuery.queryKey, ON_ANOTHER_PLAYER);
    void queryClient.invalidateQueries();
    const {played, readSession} = playInThisPlayer();
    await vi.waitUntil(() => plays.length === 1 && reads.length === 1);

    plays[0]?.(Response.json({}));
    await played;
    expect(readSession()).toEqual(ON_THIS_PLAYER);
    reads[0]?.(Response.json(ON_ANOTHER_PLAYER));
    await vi.waitUntil(() => reads.length === 2);
    reads[1]?.(Response.json(ON_THIS_PLAYER));
    await vi.waitUntil(() => queryClient.isFetching() === 0);

    expect(readSession()).toEqual(ON_THIS_PLAYER);
  });

  it('hears that the User played elsewhere before the API answered', async () => {
    const {played, readSession} = playInThisPlayer();
    await vi.waitUntil(() => plays.length === 1 && reads.length === 1);

    // What the changes stream makes it read
    reads[0]?.(Response.json(ON_ANOTHER_PLAYER));
    await vi.waitUntil(() => readSession() !== undefined);
    plays[0]?.(Response.json({}));
    await played;
    await vi.waitUntil(() => reads.length === 2);
    reads[1]?.(Response.json(ON_ANOTHER_PLAYER));

    await vi.waitFor(() => {
      expect(readSession()).toEqual(ON_ANOTHER_PLAYER);
    });
  });

  it('hears that the User played elsewhere during the first read, and never plays again', async () => {
    const {played, readSession} = playInThisPlayer();
    await vi.waitUntil(() => plays.length === 1 && reads.length === 1);
    plays[0]?.(Response.json({}));
    await played;
    await vi.waitUntil(() => reads.length === 2);

    const reloaded = reloadPlaybackSession(queryClient);
    await vi.waitUntil(() => reads.length === 3);
    reads[2]?.(Response.json(ON_ANOTHER_PLAYER));
    // The first read's answer, from before the session moved, comes last
    reads[1]?.(Response.json(ON_THIS_PLAYER));
    await reloaded;

    expect(readSession()).toEqual(ON_ANOTHER_PLAYER);
    expect(plays).toHaveLength(1);
  });

  it('fails at once when the device is offline, without trying again', async () => {
    const fetch = vi.fn(() => Promise.reject(new TypeError('Failed to fetch')));
    vi.stubGlobal('fetch', fetch);
    onlineManager.setOnline(false);

    const play = new MutationObserver(queryClient, playMediaMutation);
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    const played = play.mutate({body: {screen_id: 'this-player', media_id: 'media'}});

    await expect(played).rejects.toThrow();
    expect(fetch).toHaveBeenCalledOnce();
  });
});

describe('playbackSessionQuery', () => {
  it("asks the Instance's address set after the module loaded, as the mobile app does", async () => {
    const fetch = vi.fn(async (_request: Request) => Response.json(null));
    vi.stubGlobal('fetch', fetch);

    await queryClient.fetchQuery(playbackSessionQuery);

    expect(fetch.mock.calls[0]?.[0].url).toBe(
      'https://watchclub.example.com/api/me/playback-session',
    );
  });
});
