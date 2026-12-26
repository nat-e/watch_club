import {
  MutationObserver,
  onlineManager,
  type QueryClient,
  QueryObserver,
} from '@tanstack/react-query';
import {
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
  watchersOfContent,
  watchersQuery,
} from '../../src/watch-progress/watch-progress';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

const ALL: WatchedScope = {kind: 'all'};
// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
const WATCHED: MediaWatchProgress = {is_watched: true, percent: null};
const ALICE: CurrentUser = {
  id: '0190c0de-0000-7000-8000-000000000001',
  profile_picture_id: null,
  is_instance_administrator: false,
  preferences: {
    locale: 'en-US',
    audio_language: 'original',
    subtitle_language: 'en',
    languages_without_subtitles: ['en'],
    prefers_sdh: false,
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

describe('watchersOfContent', () => {
  const now = Date.parse('2026-12-23T12:00:00Z');
  const aliceWatched: Watcher = {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    user: {id: ALICE.id, username: ALICE.username, profile_picture_id: null},
    is_watched: true,
    last_watched_at: '2026-12-21T12:00:00Z',
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  };
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  const aliceWatching: Watcher = {...aliceWatched, is_watched: false};

  /** Returns how to word the section in the language. */
  function words(language: 'en-US' | 'fr-FR') {
    const i18n = createI18n(language, 'test', {'en-US': {}, 'fr-FR': {}, 'pl-PL': {}});
    return {t: i18n.getFixedT(language, 'core'), language, now};
  }

  it('names the User "You", and the others by their Username', () => {
    const name = (userId: string, language: 'en-US' | 'fr-FR') =>
      watchersOfContent([aliceWatched], 'movie', userId, words(language)).watchers?.[0]?.name;

    expect(name(ALICE.id, 'en-US')).toBe('You');
    expect(name(ALICE.id, 'fr-FR')).toBe('Toi');
    expect(name(BOB.id, 'en-US')).toBe('alice');
  });

  it('says who watched it, whether they finished it, and when', () => {
    const {user} = aliceWatched;

    expect(
      watchersOfContent([aliceWatched, aliceWatching], 'tv_show', BOB.id, words('en-US')),
    ).toEqual({
      heading: 'Who watched it',
      watchers: [
        {
          user,
          name: 'alice',
          badge: {isWatched: true, label: 'Watched'},
          lastWatched: '2 days ago',
        },
        {
          user,
          name: 'alice',
          badge: {isWatched: false, label: 'Watching'},
          lastWatched: '2 days ago',
        },
      ],
      emptyMessage: 'Nobody has watched it yet.',
    });
  });

  it('is about reading for a Book', () => {
    const section = watchersOfContent([aliceWatched], 'book', BOB.id, words('en-US'));

    expect(section.heading).toBe('Who read it');
    expect(section.watchers?.[0]?.badge.label).toBe('Read');
    expect(section.emptyMessage).toBe('Nobody has read it yet.');
  });

  it.each([
    ['movie', "Personne n'a encore regardé ce film."],
    ['tv_show', "Personne n'a encore regardé cette série."],
    ['sports_event', "Personne n'a encore regardé ce contenu."],
    ['book', "Personne n'a encore lu ce livre."],
  ] as const)('names a %s in French when nobody watched it', (contentType, emptyMessage) => {
    const section = watchersOfContent([], contentType, BOB.id, words('fr-FR'));

    expect(section.emptyMessage).toBe(emptyMessage);
  });

  it('has no Watchers until they load, unlike a Content that nobody watched', () => {
    expect(watchersOfContent(null, 'movie', BOB.id, words('en-US')).watchers).toBeNull();
    expect(watchersOfContent([], 'movie', BOB.id, words('en-US')).watchers).toEqual([]);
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
