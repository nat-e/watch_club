import {
  MutationObserver,
  onlineManager,
  type QueryClient,
  QueryObserver,
} from '@tanstack/react-query';
import {
  type ContentType,
  type ContinueWatchingItem,
  type CurrentUser,
  client,
  type Media,
  type MediaWatchProgress,
  type WatchedMark,
  type WatchedScope,
  type Watcher,
} from '@watchclub/api';
import {afterEach, describe, expect, it, vi} from 'vitest';
import {forgetCurrentUser, setCurrentUser} from '../../src/accounts/current-user';
import {createI18n} from '../../src/l10n';
import {createQueryClient} from '../../src/query-client';
import {
  areEpisodesWatched,
  continueWatchingQuery,
  hideMutation,
  markWatchedMutation,
  mediaWatchProgressQuery,
  watcherCard,
  watchersQuery,
} from '../../src/watch-progress/watch-progress';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

const ALL: WatchedScope = {kind: 'all'};
// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
const WATCHED: MediaWatchProgress = {is_watched: true, percent: null};
const ALICE: CurrentUser = {
  id: '0190c0de-0000-7000-8000-000000000001',
  is_instance_administrator: false,
  preferences: {
    locale: 'en-US',
    audio_language: 'original',
    subtitle_language: 'en',
    languages_without_subtitles: ['en'],
  },
  username: 'alice',
};
// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
const BOB: CurrentUser = {...ALICE, id: '0190c0de-0000-7000-8000-000000000002', username: 'bob'};

/** Returns the scope of one Episode. */
function only(mediaId: string): WatchedScope {
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  return {kind: 'media', media_id: mediaId};
}

/** Returns an Episode, such as `1-2`, the second of season 1, which came out unless told not to. */
function episode(id: string, releaseDate: string | null = '2017-03-07'): Media {
  const [season, number] = id.split('-').map(part => Number(part));
  return {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    id,
    group_number: season ?? null,
    number_in_group: number ?? null,
    title: null,
    overview: null,
    image: null,
    release_date: releaseDate,
    runtime_seconds: null,
    is_in_library: false,
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  };
}

afterEach(() => {
  vi.unstubAllGlobals();
  onlineManager.setOnline(true);
});

describe('areEpisodesWatched', () => {
  const season = [episode('1-1'), episode('1-2'), episode('1-3', null)];

  it('is once every released Episode is watched', () => {
    expect(areEpisodesWatched(season, {'1-1': WATCHED, '1-2': WATCHED}, [])).toBe(true);
    expect(areEpisodesWatched(season, {'1-1': WATCHED}, [])).toBe(false);
  });

  it('is unknown when no Episode is released', () => {
    expect(areEpisodesWatched([episode('1-1', null)], {}, [])).toBeNull();
    expect(areEpisodesWatched([], {}, [])).toBeNull();
  });

  it('follows the marks still saving, the last one first', () => {
    const savingMarks: WatchedMark[] = [
      // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
      {scope: {kind: 'group', group_number: 1}, is_watched: true},
      {scope: only('1-2'), is_watched: false},
      // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
    ];

    expect(areEpisodesWatched([episode('1-1')], {}, savingMarks)).toBe(true);
    expect(areEpisodesWatched([episode('1-2')], {}, savingMarks)).toBe(false);
    expect(areEpisodesWatched([episode('2-1')], {}, savingMarks)).toBe(false);
    expect(areEpisodesWatched(season, {}, savingMarks)).toBe(false);
  });
});

describe('markWatchedMutation', () => {
  /** The marks the API received, and the functions that answer each one, in the same order. */
  interface ReceivedMarks {
    bodies: unknown[];
    answers: Array<() => void>;
  }

  /** Receives the marks, and waits for the test to answer them. */
  function receiveMarks(): ReceivedMarks {
    const received: ReceivedMarks = {bodies: [], answers: []};
    vi.stubGlobal('fetch', async (request: Request) => {
      received.bodies.push(await request.json());
      await new Promise<void>(resolve => {
        received.answers.push(resolve);
      });
      return new Response(null, {status: 204});
    });
    return received;
  }

  /** Marks all of the Content for Alice, as a press on its control does. */
  function mark(queryClient: QueryClient, isWatched: boolean): Promise<void> {
    return new MutationObserver(queryClient, markWatchedMutation(ALICE.id, 'cinder-cove')).mutate({
      scope: ALL,
      // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
      is_watched: isWatched,
    });
  }

  it('saves the marks of a Content one at a time, then reloads its progress and its Watchers', async () => {
    const received = receiveMarks();
    const queryClient = createQueryClient();
    await setCurrentUser(queryClient, ALICE);
    const progressKey = mediaWatchProgressQuery('cinder-cove').queryKey;
    const watchersKey = watchersQuery('cinder-cove').queryKey;
    queryClient.setQueryData(progressKey, {});
    queryClient.setQueryData(watchersKey, []);

    const marks = Promise.all([mark(queryClient, true), mark(queryClient, false)]);
    await vi.waitUntil(() => received.answers.length === 1);
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    expect(received.bodies).toEqual([{is_watched: true, scope: ALL}]);
    received.answers[0]?.();
    await vi.waitUntil(() => received.answers.length === 2);
    received.answers[1]?.();
    await marks;

    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    expect(received.bodies[1]).toEqual({is_watched: false, scope: ALL});
    expect(queryClient.getQueryState(progressKey)?.isInvalidated).toBe(true);
    expect(queryClient.getQueryState(watchersKey)?.isInvalidated).toBe(true);
  });

  it('fails at once when the device is offline', async () => {
    vi.stubGlobal('fetch', () => Promise.reject(new TypeError('Failed to fetch')));
    onlineManager.setOnline(false);
    const queryClient = createQueryClient();
    await setCurrentUser(queryClient, ALICE);

    await expect(mark(queryClient, true)).rejects.toThrow();
    expect(queryClient.isMutating()).toBe(0);
  });

  it("doesn't save a mark for the next User once the User signed out", async () => {
    const received = receiveMarks();
    const queryClient = createQueryClient();
    await setCurrentUser(queryClient, ALICE);

    const first = mark(queryClient, true);
    const second = mark(queryClient, false);
    await vi.waitUntil(() => received.answers.length === 1);
    await forgetCurrentUser(queryClient);
    await setCurrentUser(queryClient, BOB);
    received.answers[0]?.();

    await first;
    await expect(second).rejects.toThrow('signed out');
    expect(received.bodies).toHaveLength(1);
  });
});

describe('watcherCard', () => {
  const Now = Date.parse('2026-12-23T12:00:00Z');
  const AliceWatched: Watcher = {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    user: {id: ALICE.id, username: ALICE.username},
    is_watched: true,
    last_watched_at: '2026-12-21T12:00:00Z',
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  };
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  const ALICE_WATCHING: Watcher = {...AliceWatched, is_watched: false};

  /** Returns how to write a card in the language. */
  function words(language: 'en-US' | 'fr-FR') {
    const i18n = createI18n(language, 'test', {'en-US': {}, 'fr-FR': {}});
    return {t: i18n.getFixedT(language, 'core'), language, now: Now};
  }

  it('names the User "You", and the others by their Username', () => {
    expect(watcherCard(AliceWatched, 'movie', ALICE.id, words('en-US'))).toEqual({
      user: AliceWatched.user,
      name: 'You',
      badge: {isWatched: true, label: 'Watched'},
      lastWatched: '2 days ago',
    });
    expect(watcherCard(AliceWatched, 'movie', ALICE.id, words('fr-FR')).name).toBe('Toi');
    expect(watcherCard(AliceWatched, 'movie', BOB.id, words('en-US')).name).toBe('alice');
  });

  it('says whether they finished it, or read it for a Book', () => {
    const label = (watcher: Watcher, contentType: ContentType) =>
      watcherCard(watcher, contentType, BOB.id, words('en-US')).badge.label;

    expect(label(AliceWatched, 'tv_show')).toBe('Watched');
    expect(label(ALICE_WATCHING, 'tv_show')).toBe('Watching');
    expect(label(AliceWatched, 'book')).toBe('Read');
  });

  it('is "now" when the server\'s clock is ahead of the device\'s', () => {
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    const ahead: Watcher = {...AliceWatched, last_watched_at: '2026-12-23T12:00:02Z'};

    expect(watcherCard(ahead, 'movie', BOB.id, words('en-US')).lastWatched).toBe('now');
  });
});

describe('hideMutation', () => {
  it('is saving until Continue Watching has reloaded, so the Content never shows again in between', async () => {
    vi.stubGlobal('fetch', () => Promise.resolve(new Response(null, {status: 204})));
    const queryClient = createQueryClient();
    queryClient.setQueryData(continueWatchingQuery.queryKey, []);
    const reload = Promise.withResolvers<ContinueWatchingItem[]>();
    const reloadContinueWatching = vi.fn(() => reload.promise);
    // Home shows it
    const leaveHome = new QueryObserver(queryClient, {
      queryKey: continueWatchingQuery.queryKey,
      queryFn: reloadContinueWatching,
      staleTime: Number.POSITIVE_INFINITY,
    }).subscribe(() => undefined);

    const hiding = new MutationObserver(queryClient, hideMutation(ALICE.id)).mutate(
      'example-movie',
    );
    await vi.waitFor(() => {
      expect(reloadContinueWatching).toHaveBeenCalledOnce();
    });
    const savingWhileItReloads = queryClient.isMutating({
      mutationKey: hideMutation(ALICE.id).mutationKey,
    });
    const savingForTheNextUser = queryClient.isMutating({
      mutationKey: hideMutation(BOB.id).mutationKey,
    });
    reload.resolve([]);
    await hiding;
    leaveHome();

    expect(savingWhileItReloads).toBe(1);
    expect(savingForTheNextUser).toBe(0);
    expect(queryClient.isMutating()).toBe(0);
  });

  it('fails at once when the device is offline', async () => {
    vi.stubGlobal('fetch', () => Promise.reject(new TypeError('Failed to fetch')));
    onlineManager.setOnline(false);
    const queryClient = createQueryClient();

    const hiding = new MutationObserver(queryClient, hideMutation(ALICE.id)).mutate(
      'example-movie',
    );

    await expect(hiding).rejects.toThrow();
    expect(queryClient.isMutating()).toBe(0);
  });
});
