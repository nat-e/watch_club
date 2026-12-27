import {QueryClient, QueryObserver} from '@tanstack/react-query';
import type {UserWatchingNow} from '@watchclub/api';
import {afterEach, describe, expect, it, vi} from 'vitest';
import {activityFeedQuery} from '../src/activity-feed/activity-feed';
import {listenToChanges} from '../src/changes';
import {playStateQuery} from '../src/contents/play-state';
import {forYouQuery} from '../src/home/for-you';
import {playbackSessionQuery} from '../src/playback-sessions/playback-session';
import {watchingNowQuery} from '../src/playback-sessions/watching-now';
import {myRequestsQuery, unseenCountQuery} from '../src/requests/requests';
import {
  continueWatchingQuery,
  mediaWatchProgressQuery,
  watchersQuery,
} from '../src/watch-progress/watch-progress';

const INSTANCE_URL = 'https://watchclub.example.com';

/** The stream the API answers with, which a test writes events into. */
interface FakeStream {
  /** Sends the lines of one event, such as `data: {…}` */
  send: (event: string) => void;
  /** Ends the stream, as a lost connection does */
  end: () => void;
}

/** The API's answers to the app's attempts to open the stream, in order. */
interface FakeApi {
  /** How many times the app opened the stream */
  readonly openCount: number;
  /** Waits for the app's next attempt, and answers it with a stream */
  nextStream: () => Promise<FakeStream>;
  /** Waits for the app's next attempt, and refuses it */
  refuseNext: () => Promise<void>;
}

/** Answers the app's attempts to open the stream, one at a time. */
function fakeChangesApi(): FakeApi {
  const attempts: Array<(answer: Response) => void> = [];
  const api = {
    openCount: 0,
    async nextAttempt(): Promise<(answer: Response) => void> {
      await vi.waitUntil(() => attempts.length > 0);
      const attempt = attempts.shift();
      if (!attempt) {
        throw new Error('no attempt to answer');
      }
      return attempt;
    },
    async nextStream(): Promise<FakeStream> {
      const answer = await api.nextAttempt();
      let lines: ReadableStreamDefaultController<Uint8Array> | undefined;
      const body = new ReadableStream<Uint8Array>({
        start: controller => {
          lines = controller;
        },
      });
      answer(new Response(body, {status: 200, headers: {'content-type': 'text/event-stream'}}));
      return {
        send: event => {
          lines?.enqueue(new TextEncoder().encode(event));
        },
        end: () => {
          lines?.close();
        },
      };
    },
    async refuseNext(): Promise<void> {
      const answer = await api.nextAttempt();
      answer(new Response('', {status: 503}));
    },
  };

  vi.stubGlobal('fetch', () => {
    api.openCount += 1;
    return new Promise<Response>(resolve => {
      attempts.push(resolve);
    });
  });
  return api;
}

/** Listens to the changes with the test's fetch, and stops after the test. */
function listen(queryClient: QueryClient): () => void {
  const stop = listenToChanges(queryClient, INSTANCE_URL, globalThis.fetch);
  stops.push(stop);
  return stop;
}

const stops: Array<() => void> = [];

afterEach(() => {
  for (const stop of stops.splice(0)) {
    stop();
  }
  vi.unstubAllGlobals();
});

/** An availability change, as the API sends it. */
const AVAILABILITY_CHANGE = 'data: {"kind":"availability","content_id":"comet"}\n\n';

/** A change of the User's progress, as the API sends it. */
const WATCH_PROGRESS_CHANGE = 'data: {"kind":"watch_progress","content_id":"comet"}\n\n';

/** Returns whether the query the key names has to be loaded again. */
function isReloading(queryClient: QueryClient, queryKey: readonly unknown[]): boolean {
  return queryClient.getQueryState(queryKey)?.isInvalidated === true;
}

/** A client with the queries a change about the Comet reloads already loaded. */
function clientWithRequests(): QueryClient {
  const queryClient = new QueryClient();
  markLoaded(queryClient);
  return queryClient;
}

/** Fills the queries again, so that only what happens next marks one to be loaded again. */
function markLoaded(queryClient: QueryClient): void {
  for (const contentId of ['comet', 'adrift']) {
    queryClient.setQueryData(playStateQuery(contentId).queryKey, {
      availability: {kind: 'requestable'},
      // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
      watch_progress: {
        status: 'not_started',
        next_media: null,
        percent: null,
        can_mark_watched: true,
      },
      // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
    });
    queryClient.setQueryData(mediaWatchProgressQuery(contentId).queryKey, {});
    queryClient.setQueryData(watchersQuery(contentId).queryKey, []);
  }
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  queryClient.setQueryData(myRequestsQuery.queryKey, {ready: [], on_the_way: []});
  queryClient.setQueryData(unseenCountQuery.queryKey, {count: 0});
  queryClient.setQueryData(continueWatchingQuery.queryKey, []);
  queryClient.setQueryData(forYouQuery.queryKey, []);
  queryClient.setQueryData(watchingNowQuery.queryKey, []);
  queryClient.setQueryData(activityFeedQuery.queryKey, {pages: [], pageParams: []});
}

describe('listenToChanges', () => {
  it('reloads what the Content offers, My Requests, the Unseen count and For You on an availability change', async () => {
    const api = fakeChangesApi();
    const queryClient = clientWithRequests();
    listen(queryClient);

    const stream = await api.nextStream();
    // Opening reloads every query: only the change's own keys are left to see
    await vi.waitFor(() => {
      expect(isReloading(queryClient, myRequestsQuery.queryKey)).toBe(true);
    });
    markLoaded(queryClient);

    stream.send(AVAILABILITY_CHANGE);

    await vi.waitFor(() => {
      expect(isReloading(queryClient, playStateQuery('comet').queryKey)).toBe(true);
    });
    expect(isReloading(queryClient, myRequestsQuery.queryKey)).toBe(true);
    expect(isReloading(queryClient, unseenCountQuery.queryKey)).toBe(true);
    expect(isReloading(queryClient, forYouQuery.queryKey)).toBe(true);
    expect(isReloading(queryClient, playStateQuery('adrift').queryKey)).toBe(false);
  });

  it('reloads what every Content offers, My Requests, the Unseen count and For You once a Source comes or goes', async () => {
    const api = fakeChangesApi();
    const queryClient = clientWithRequests();
    listen(queryClient);
    const stream = await api.nextStream();
    await vi.waitFor(() => {
      expect(isReloading(queryClient, myRequestsQuery.queryKey)).toBe(true);
    });
    markLoaded(queryClient);

    stream.send('data: {"kind":"every_availability"}\n\n');

    await vi.waitFor(() => {
      expect(isReloading(queryClient, forYouQuery.queryKey)).toBe(true);
    });
    const reloading = queryClient.getQueryCache().findAll({
      predicate: query => query.state.isInvalidated,
    });
    expect(new Set(reloading.map(query => query.queryKey))).toEqual(
      new Set([
        playStateQuery('comet').queryKey,
        playStateQuery('adrift').queryKey,
        myRequestsQuery.queryKey,
        unseenCountQuery.queryKey,
        forYouQuery.queryKey,
      ]),
    );
  });

  it("reloads the Content's play state, its Media's progress, its Watchers and Continue Watching on a watch progress change", async () => {
    const api = fakeChangesApi();
    const queryClient = clientWithRequests();
    listen(queryClient);
    const stream = await api.nextStream();
    await vi.waitFor(() => {
      expect(isReloading(queryClient, myRequestsQuery.queryKey)).toBe(true);
    });
    markLoaded(queryClient);

    stream.send(WATCH_PROGRESS_CHANGE);

    await vi.waitFor(() => {
      expect(isReloading(queryClient, playStateQuery('comet').queryKey)).toBe(true);
    });
    expect(isReloading(queryClient, mediaWatchProgressQuery('comet').queryKey)).toBe(true);
    expect(isReloading(queryClient, watchersQuery('comet').queryKey)).toBe(true);
    expect(isReloading(queryClient, watchersQuery('adrift').queryKey)).toBe(false);
    expect(isReloading(queryClient, continueWatchingQuery.queryKey)).toBe(true);
    expect(isReloading(queryClient, playStateQuery('adrift').queryKey)).toBe(false);
    expect(isReloading(queryClient, myRequestsQuery.queryKey)).toBe(false);
  });

  it("reloads the Playback Session on the session's change", async () => {
    const api = fakeChangesApi();
    const queryClient = clientWithRequests();
    listen(queryClient);
    const stream = await api.nextStream();
    await vi.waitFor(() => {
      expect(isReloading(queryClient, myRequestsQuery.queryKey)).toBe(true);
    });
    markLoaded(queryClient);
    queryClient.setQueryData(playbackSessionQuery.queryKey, null);

    stream.send('data: {"kind":"playback_session"}\n\n');

    await vi.waitFor(() => {
      expect(isReloading(queryClient, playbackSessionQuery.queryKey)).toBe(true);
    });
    expect(isReloading(queryClient, myRequestsQuery.queryKey)).toBe(false);
  });

  it.each([
    {kind: 'watching_now', reloaded: watchingNowQuery.queryKey},
    {kind: 'activity_feed', reloaded: activityFeedQuery.queryKey},
  ])('reloads only its own query on a $kind change', async ({kind, reloaded}) => {
    const api = fakeChangesApi();
    const queryClient = clientWithRequests();
    listen(queryClient);
    const stream = await api.nextStream();
    await vi.waitFor(() => {
      expect(isReloading(queryClient, reloaded)).toBe(true);
    });
    markLoaded(queryClient);

    stream.send(`data: {"kind":"${kind}"}\n\n`);

    await vi.waitFor(() => {
      expect(isReloading(queryClient, reloaded)).toBe(true);
    });
    const reloading = queryClient.getQueryCache().findAll({
      predicate: query => query.state.isInvalidated,
    });
    expect(reloading.map(query => query.queryKey)).toEqual([reloaded]);
  });

  it('reloads a query whose first answer was on its way as it changed', async () => {
    const api = fakeChangesApi();
    const queryClient = new QueryClient();
    listen(queryClient);
    const stream = await api.nextStream();
    const answers: Array<(users: UserWatchingNow[]) => void> = [];
    const observer = new QueryObserver(queryClient, {
      ...watchingNowQuery,
      queryFn: () =>
        new Promise<UserWatchingNow[]>(resolve => {
          answers.push(resolve);
        }),
    });
    stops.push(observer.subscribe(() => undefined));

    // Several changes only take one reload
    stream.send('data: {"kind":"watching_now"}\n\n');
    stream.send('data: {"kind":"watching_now"}\n\n');
    // The stream reads them some time later
    await new Promise(resolve => {
      setTimeout(resolve, 20);
    });
    answers[0]?.([]);

    await vi.waitFor(() => {
      expect(answers).toHaveLength(2);
    });
    answers[1]?.([]);
    await new Promise(resolve => {
      setTimeout(resolve, 20);
    });
    expect(answers).toHaveLength(2);
  });

  it('reloads every query each time the stream opens, as the app may have missed changes', async () => {
    const api = fakeChangesApi();
    const queryClient = clientWithRequests();
    queryClient.setQueryData(['inbox'], ['a conversation']);
    listen(queryClient);

    await api.nextStream();

    await vi.waitFor(() => {
      expect(isReloading(queryClient, ['inbox'])).toBe(true);
    });
  });

  it('reloads a query whose first answer was on its way as the stream opened', async () => {
    const api = fakeChangesApi();
    const queryClient = new QueryClient();
    const answers: Array<(users: UserWatchingNow[]) => void> = [];
    const observer = new QueryObserver(queryClient, {
      ...watchingNowQuery,
      queryFn: () =>
        new Promise<UserWatchingNow[]>(resolve => {
          answers.push(resolve);
        }),
    });
    stops.push(observer.subscribe(() => undefined));
    listen(queryClient);

    // Something may have changed after the answer was read, and before this
    await api.nextStream();
    await new Promise(resolve => {
      setTimeout(resolve, 20);
    });
    answers[0]?.([]);

    await vi.waitFor(() => {
      expect(answers).toHaveLength(2);
    });
  });

  it('opens the stream again once it fails', async () => {
    vi.useFakeTimers();
    const api = fakeChangesApi();
    listen(new QueryClient());

    await api.refuseNext();
    await vi.waitUntil(() => api.openCount === 1);
    await vi.advanceTimersByTimeAsync(2_000);

    expect(api.openCount).toBe(2);
    vi.useRealTimers();
  });

  it('opens the stream again once it falls silent', async () => {
    vi.useFakeTimers();
    const api = fakeChangesApi();
    listen(new QueryClient());
    const stream = await api.nextStream();
    stream.send(': ready\n\n');

    await vi.advanceTimersByTimeAsync(31_000);

    expect(api.openCount).toBe(2);
    vi.useRealTimers();
  });

  it('reads no more changes once it is stopped', async () => {
    const api = fakeChangesApi();
    const queryClient = clientWithRequests();
    const stop = listen(queryClient);
    const stream = await api.nextStream();
    await vi.waitFor(() => {
      expect(isReloading(queryClient, myRequestsQuery.queryKey)).toBe(true);
    });

    stop();
    markLoaded(queryClient);
    stream.send(AVAILABILITY_CHANGE);

    await expect.poll(() => isReloading(queryClient, myRequestsQuery.queryKey)).toBe(false);
  });
});
