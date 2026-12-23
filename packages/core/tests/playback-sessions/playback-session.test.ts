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
const ON_THIS_PLAYER: PlaybackSession = {screen_id: 'this-player'};
const ON_ANOTHER_PLAYER: PlaybackSession = {screen_id: 'another-player'};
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

describe('playbackSessionQuery', () => {
  /** Reads the session as the Player does once it played, until the test ends. */
  function observeSession() {
    const observer = new QueryObserver(queryClient, playbackSessionQuery('this-player', 'media'));
    observer.subscribe(() => undefined);
    return observer;
  }

  it('is on this Screen until the API answers', async () => {
    vi.stubGlobal('fetch', async () => Response.json(ON_ANOTHER_PLAYER));

    const observer = observeSession();

    expect(observer.getCurrentResult().data).toEqual(ON_THIS_PLAYER);
    await vi.waitFor(() => {
      expect(observer.getCurrentResult().data).toEqual(ON_ANOTHER_PLAYER);
    });
  });

  it('reads the session again when it moves while the first read is on its way', async () => {
    const answers: Array<(response: Response) => void> = [];
    vi.stubGlobal(
      'fetch',
      () =>
        new Promise<Response>(resolve => {
          answers.push(resolve);
        }),
    );
    const observer = observeSession();
    await vi.waitUntil(() => answers.length === 1);

    const reloaded = reloadPlaybackSession(queryClient);
    await vi.waitUntil(() => answers.length === 2);
    answers[1]?.(Response.json(ON_ANOTHER_PLAYER));
    // The first read's answer, from before the session moved, comes last
    answers[0]?.(Response.json(ON_THIS_PLAYER));
    await reloaded;

    expect(observer.getCurrentResult().data).toEqual(ON_ANOTHER_PLAYER);
  });
});

describe('playMediaMutation', () => {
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
