import {InfiniteQueryObserver, infiniteQueryOptions, QueryClient} from '@tanstack/react-query';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {loadNextPage} from '../src/load-next-page';

const PAGE_COUNT = 3;

/** The time a page takes to load, in milliseconds */
const LOAD_TIME = 100;

/** Loads a page, whose number is also its content */
const loadPage = vi.fn<(page: number) => Promise<number>>();

const pagesQuery = infiniteQueryOptions({
  queryKey: ['pages'],
  // Reads the signal, as the API's client does, so that the query stops once no screen shows it
  queryFn: ({pageParam, signal}) => {
    signal.throwIfAborted();
    return loadPage(pageParam);
  },
  initialPageParam: 1,
  getNextPageParam: lastPage => (lastPage < PAGE_COUNT ? lastPage + 1 : null),
  select: data => data.pages,
  retry: false,
});

/** Opens a list whose first page is cached, which reloads it, as a screen does. */
function openList() {
  const queryClient = new QueryClient();
  queryClient.setQueryData(pagesQuery.queryKey, {pages: [1], pageParams: [1]}, {updatedAt: 1});
  const observer = new InfiniteQueryObserver(queryClient, pagesQuery);
  const close = observer.subscribe(() => undefined);
  return {
    observer,
    close,
    reload: () => queryClient.invalidateQueries({queryKey: pagesQuery.queryKey}),
    loadNextPage: () =>
      loadNextPage(queryClient, observer.getCurrentQuery().queryHash, observer.fetchNextPage),
  };
}

beforeEach(() => {
  vi.useFakeTimers();
  loadPage.mockReset().mockImplementation(async page => {
    await new Promise(resolve => setTimeout(resolve, LOAD_TIME));
    return page;
  });
});

afterEach(() => {
  vi.useRealTimers();
});

describe('loadNextPage', () => {
  it('loads the next page once the first one, which is reloading, came', async () => {
    const list = openList();
    expect(list.observer.getCurrentResult().isRefetching).toBe(true);

    // The end is in view from the start, and asks only once
    const loading = list.loadNextPage();
    await vi.runAllTimersAsync();
    await loading;

    expect(list.observer.getCurrentResult().data).toEqual([1, 2]);
    expect(loadPage.mock.calls).toEqual([[1], [2]]);
    list.close();
  });

  it('loads the next page again when a reload took its place', async () => {
    const list = openList();
    await vi.runAllTimersAsync();

    const loading = list.loadNextPage();
    await vi.advanceTimersByTimeAsync(LOAD_TIME / 2);
    void list.reload();
    await vi.runAllTimersAsync();
    await loading;

    expect(list.observer.getCurrentResult().data).toEqual([1, 2]);
    list.close();
  });

  it('loads the next page once when asked twice during a reload', async () => {
    const list = openList();

    const loading = Promise.all([list.loadNextPage(), list.loadNextPage()]);
    await vi.runAllTimersAsync();
    await loading;

    expect(list.observer.getCurrentResult().data).toEqual([1, 2]);
    expect(loadPage.mock.calls).toEqual([[1], [2]]);
    list.close();
  });

  it("doesn't try again after the next page failed", async () => {
    const list = openList();
    await vi.runAllTimersAsync();
    loadPage.mockClear().mockRejectedValue(new Error('no answer'));

    await list.loadNextPage();
    await vi.runAllTimersAsync();

    expect(list.observer.getCurrentResult().isFetchNextPageError).toBe(true);
    expect(loadPage.mock.calls).toEqual([[2]]);
    list.close();
  });

  it('loads nothing more once the list closed', async () => {
    const list = openList();

    const loading = list.loadNextPage();
    await vi.advanceTimersByTimeAsync(LOAD_TIME / 2);
    list.close();
    await vi.runAllTimersAsync();
    await loading;

    expect(loadPage.mock.calls).toEqual([[1]]);
  });
});
