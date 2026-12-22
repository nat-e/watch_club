import {MutationObserver, type QueryClient} from '@tanstack/react-query';
import {client, type Media, type MediaWatchProgress, type WatchedScope} from '@watchclub/api';
import {afterEach, describe, expect, it, vi} from 'vitest';
import {createQueryClient} from '../../src/query-client';
import {
  areEpisodesWatched,
  markWatchedMutation,
  mediaWatchProgressQuery,
  type WatchedMark,
} from '../../src/watch-progress/watch-progress';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

const ALL: WatchedScope = {kind: 'all'};
// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
const SEASON_1: WatchedScope = {kind: 'group', group_number: 1};
const WATCHED: MediaWatchProgress = {is_watched: true};
// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case

/** Returns the scope of one Episode. */
function only(mediaId: string): WatchedScope {
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  return {kind: 'media', media_id: mediaId};
}

/** Returns an Episode, such as `1-2`, the second of season 1, which came out unless told not to. */
function episode(id: string, releaseDate: string | null = '2019-05-06'): Media {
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
});

describe('areEpisodesWatched', () => {
  const episodes = [episode('1-1'), episode('1-2'), episode('1-3', null), episode('2-1')];

  it('is once every released Episode of the scope is watched', () => {
    const progress = {'1-1': WATCHED, '1-2': WATCHED};

    expect(areEpisodesWatched(episodes, progress, SEASON_1, [])).toBe(true);
    expect(areEpisodesWatched(episodes, progress, only('1-2'), [])).toBe(true);
    expect(areEpisodesWatched(episodes, progress, only('2-1'), [])).toBe(false);
    expect(areEpisodesWatched(episodes, progress, ALL, [])).toBe(false);
  });

  it('is unknown when no Episode of the scope is released', () => {
    expect(areEpisodesWatched([episode('1-1', null)], {}, ALL, [])).toBeNull();
    expect(areEpisodesWatched([], {}, ALL, [])).toBeNull();
  });

  it('follows the marks still saving, the last one first', () => {
    const savingMarks: WatchedMark[] = [
      {scope: ALL, isWatched: true},
      {scope: only('1-2'), isWatched: false},
    ];

    expect(areEpisodesWatched(episodes, {}, only('1-1'), savingMarks)).toBe(true);
    expect(areEpisodesWatched(episodes, {}, only('1-2'), savingMarks)).toBe(false);
    expect(areEpisodesWatched(episodes, {}, SEASON_1, savingMarks)).toBe(false);
  });
});

describe('markWatchedMutation', () => {
  /** Marks all of the Content, as a press on its control does. */
  function mark(queryClient: QueryClient, isWatched: boolean): Promise<void> {
    return new MutationObserver(queryClient, markWatchedMutation('chernobyl')).mutate({
      scope: ALL,
      isWatched,
    });
  }

  it('saves the marks of a Content one at a time, then reloads its progress', async () => {
    const savedMarks: unknown[] = [];
    const answers: Array<() => void> = [];
    vi.stubGlobal('fetch', async (request: Request) => {
      savedMarks.push(await request.json());
      await new Promise<void>(resolve => {
        answers.push(resolve);
      });
      return new Response(null, {status: 204});
    });
    const queryClient = createQueryClient();
    const progressKey = mediaWatchProgressQuery('chernobyl').queryKey;
    queryClient.setQueryData(progressKey, {});

    const marks = Promise.all([mark(queryClient, true), mark(queryClient, false)]);
    await vi.waitUntil(() => answers.length === 1);
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    expect(savedMarks).toEqual([{is_watched: true, scope: ALL}]);
    answers[0]?.();
    await vi.waitUntil(() => answers.length === 2);
    answers[1]?.();
    await marks;

    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    expect(savedMarks[1]).toEqual({is_watched: false, scope: ALL});
    expect(queryClient.getQueryState(progressKey)?.isInvalidated).toBe(true);
  });
});
