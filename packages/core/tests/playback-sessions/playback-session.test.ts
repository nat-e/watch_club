import {
  MutationObserver,
  onlineManager,
  type QueryClient,
  QueryObserver,
} from '@tanstack/react-query';
import {
  client,
  type MediaFileToPlay,
  type PlaybackSession,
  type ScreenPlayback,
} from '@watchclub/api';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {
  forgetClosedPlayer,
  playbackSessionQuery,
  playMediaFileMutation,
  reloadPlaybackSession,
  remotePlaybackQuery,
} from '../../src/playback-sessions/playback-session';
import {createQueryClient} from '../../src/query-client';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
const TO_PLAY: MediaFileToPlay = {
  screen_id: 'this-player',
  media_file_id: 'file',
  start_from: 'last_position',
};
const ON_THIS_PLAYER: PlaybackSession = {screen_id: 'this-player', tv: null, player: null};
const ON_ANOTHER_PLAYER: PlaybackSession = {screen_id: 'another-player', tv: null, player: null};
const PLAYING_ON_TV: ScreenPlayback = {
  screen_name: 'Living Room',
  content: {id: 'content', content_type: 'movie', external_id: '9000003', title: 'The Paper Comet'},
  media: [{id: 'media', title: null, group_number: null, number_in_group: null}],
  media_file_id: 'file',
  parts: [],
  image: null,
  duration_seconds: 1200,
  position_seconds: 60,
  is_paused: false,
  audio_tracks: [],
  audio_track_id: null,
  text_tracks: [],
  text_track_id: null,
  qualities: [],
  quality: null,
};
const ON_TV: PlaybackSession = {screen_id: 'tv', tv: PLAYING_ON_TV, player: null};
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

describe('remotePlaybackQuery', () => {
  it('reads what the Screen plays once, then only once it changed', async () => {
    let session: PlaybackSession = ON_TV;
    const fetch = vi.fn(async () => Response.json(session));
    vi.stubGlobal('fetch', fetch);

    /** Reads it as each Play button does, until the test ends. */
    const observe = () => {
      const observer = new QueryObserver(queryClient, remotePlaybackQuery);
      observer.subscribe(() => undefined);
      return observer;
    };
    const observer = observe();
    await vi.waitUntil(() => observer.getCurrentResult().isSuccess);
    expect(observer.getCurrentResult().data?.screen_name).toBe('Living Room');
    observe();
    expect(fetch).toHaveBeenCalledOnce();

    session = ON_ANOTHER_PLAYER;
    await reloadPlaybackSession(queryClient);

    expect(observer.getCurrentResult().data).toBeNull();

    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    session = {...ON_ANOTHER_PLAYER, player: {...PLAYING_ON_TV, screen_name: 'Chrome on Mac'}};
    await reloadPlaybackSession(queryClient);

    expect(observer.getCurrentResult().data?.screen_name).toBe('Chrome on Mac');
  });
});

describe('forgetClosedPlayer', () => {
  const inThisBrowser = {...ON_THIS_PLAYER, player: PLAYING_ON_TV};

  it('takes the Player that closes off the Remote, whatever an answer on its way says', async () => {
    const reads: Answer[] = [];
    vi.stubGlobal(
      'fetch',
      () =>
        new Promise<Response>(resolve => {
          reads.push(resolve);
        }),
    );
    queryClient.setQueryData(playbackSessionQuery.queryKey, inThisBrowser);
    new QueryObserver(queryClient, playbackSessionQuery).subscribe(() => undefined);
    void reloadPlaybackSession(queryClient);
    await vi.waitUntil(() => reads.length === 1);

    forgetClosedPlayer(queryClient, 'this-player');
    reads[0]?.(Response.json(inThisBrowser));
    await vi.waitUntil(() => queryClient.isFetching() === 0);

    expect(queryClient.getQueryData(playbackSessionQuery.queryKey)).toEqual(ON_THIS_PLAYER);
  });

  it('leaves the Player that took over on the Remote', () => {
    const elsewhere = {...ON_ANOTHER_PLAYER, player: PLAYING_ON_TV};
    queryClient.setQueryData(playbackSessionQuery.queryKey, elsewhere);

    forgetClosedPlayer(queryClient, 'this-player');

    expect(queryClient.getQueryData(playbackSessionQuery.queryKey)).toEqual(elsewhere);
  });
});

/** Answers a request that waits for it. */
type Answer = (response: Response) => void;

/** The requests that wait for the API's answer, in the order they came. */
let plays: Answer[];
let reads: Answer[];

/** Answers that the Media File plays on this Screen, without what a Player needs of it. */
function playedOn(screenId: string): Response {
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  return Response.json({screen_id: screenId});
}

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
  const play = new MutationObserver(queryClient, playMediaFileMutation);
  const played = play.mutate({body: TO_PLAY});
  return {played, readSession: () => session.getCurrentResult().data};
}

describe('playMediaFileMutation', () => {
  it('forgets the answers from before the Player played, also the one on its way', async () => {
    queryClient.setQueryData(playbackSessionQuery.queryKey, ON_ANOTHER_PLAYER);
    void queryClient.invalidateQueries();
    const {played, readSession} = playInThisPlayer();
    await vi.waitUntil(() => plays.length === 1 && reads.length === 1);

    plays[0]?.(playedOn('this-player'));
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
    plays[0]?.(playedOn('this-player'));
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
    plays[0]?.(playedOn('this-player'));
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

  it('waits for what the TV plays, rather than an answer from before, when the User is on one', async () => {
    const {played, readSession} = playInThisPlayer();
    await vi.waitUntil(() => plays.length === 1 && reads.length === 1);

    plays[0]?.(playedOn('tv'));
    await vi.waitUntil(() => reads.length === 2);
    reads[0]?.(Response.json(ON_ANOTHER_PLAYER));
    reads[1]?.(Response.json(ON_TV));
    await played;

    expect(readSession()).toEqual(ON_TV);
  });

  it('fails at once when the device is offline, without trying again', async () => {
    const fetch = vi.fn(() => Promise.reject(new TypeError('Failed to fetch')));
    vi.stubGlobal('fetch', fetch);
    onlineManager.setOnline(false);

    const play = new MutationObserver(queryClient, playMediaFileMutation);
    const played = play.mutate({body: TO_PLAY});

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
