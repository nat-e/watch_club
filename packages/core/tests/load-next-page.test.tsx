// @vitest-environment jsdom
import {
  infiniteQueryOptions,
  onlineManager,
  QueryClient,
  QueryClientProvider,
} from '@tanstack/react-query';
import {act, useEffect} from 'react';
import {createRoot} from 'react-dom/client';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {type PagedQuery, usePagedQuery} from '../src/load-next-page';

const PAGE_COUNT = 3;

/** The time a page takes to load, in milliseconds */
const LOAD_TIME = 100;

/** The time that passes between two renders at most, in milliseconds */
const TIME_STEP = 10;

/** Loads a page of the list with this name, such as "films 2", which is also its content */
const loadPage = vi.fn<(page: string) => Promise<string>>();

/** Returns the page after `LOAD_TIME`. */
async function loadSlowly(page: string): Promise<string> {
  await new Promise(resolve => {
    setTimeout(resolve, LOAD_TIME);
  });
  return page;
}

/** Returns the query of the pages of the list with this name. */
function pagesQuery(name: string) {
  return infiniteQueryOptions({
    queryKey: ['pages', name],
    // Reads the signal, as the API's client does, so that the query stops once no screen shows it
    queryFn: ({pageParam, signal}) => {
      signal.throwIfAborted();
      return loadPage(`${name} ${pageParam}`);
    },
    initialPageParam: 1,
    getNextPageParam: (_lastPage, pages) => (pages.length < PAGE_COUNT ? pages.length + 1 : null),
    select: data => data.pages,
  });
}

let queryClient: QueryClient;
/** The functions that close the screens a test left open */
let closeScreens: Array<() => Promise<void>>;

/** Puts the first page of a list in the cache, old enough to reload once a screen shows it. */
function cacheFirstPage(name: string) {
  queryClient.setQueryData(
    pagesQuery(name).queryKey,
    {pages: [`${name} 1`], pageParams: [1]},
    {updatedAt: 1},
  );
}

/** Reloads the pages of a list, as a change on the server does. */
async function reload(name: string) {
  await act(() => {
    void queryClient.invalidateQueries({queryKey: pagesQuery(name).queryKey});
  });
}

/** Lets time pass, in small steps: React shows what changed at the end of each one. */
async function wait(milliseconds: number) {
  for (let waited = 0; waited < milliseconds; waited += TIME_STEP) {
    await act(() => vi.advanceTimersByTimeAsync(TIME_STEP));
  }
}

/** Waits until nothing loads any more, or until there was time to load many more pages. */
async function waitForPages() {
  await wait(20 * LOAD_TIME);
}

/** A screen that shows a list. */
interface Screen {
  /** Returns what the screen shows now */
  list: () => PagedQuery<string[], Error>;
  /** Calls the `loadMore` that the screen has now */
  loadMore: () => Promise<void>;
  /** Shows another list in the same screen, as a change of filters does */
  show: (name: string) => Promise<void>;
  close: () => Promise<void>;
}

/** Opens a screen that shows a list, whose end is in view all the time or never. */
async function openScreen(name: string, {isEndInView = false} = {}): Promise<Screen> {
  let list: PagedQuery<string[], Error> | undefined;
  const root = createRoot(document.createElement('div'));
  const show = async (shownName: string) => {
    await act(() => {
      root.render(
        <QueryClientProvider client={queryClient}>
          <List
            name={shownName}
            isEndInView={isEndInView}
            onRender={rendered => {
              list = rendered;
            }}
          />
        </QueryClientProvider>,
      );
    });
  };
  const close = async () => {
    await act(() => {
      root.unmount();
    });
  };
  closeScreens.push(close);
  await show(name);

  const currentList = () => {
    if (list === undefined) {
      throw new Error('The screen shows no list');
    }
    return list;
  };
  return {
    list: currentList,
    loadMore: async () => {
      await act(() => {
        currentList().loadMore();
      });
    },
    show,
    close,
  };
}

/** A list, which tells the test what it shows. */
function List({
  name,
  isEndInView,
  onRender,
}: {
  name: string;
  isEndInView: boolean;
  onRender: (list: PagedQuery<string[], Error>) => void;
}) {
  const list = usePagedQuery(pagesQuery(name));
  onRender(list);
  return isEndInView && list.hasNextPage ? (
    <EndOfList loadMore={list.loadMore} loadedPages={list.data?.length ?? 0} />
  ) : null;
}

/** The end of a list, in view, which asks for pages as the web app's `LoadMore` does. */
function EndOfList({loadMore, loadedPages}: {loadMore: () => void; loadedPages: number}) {
  useEffect(() => {
    if (loadedPages > 0) {
      loadMore();
    }
  }, [loadMore, loadedPages]);
  return null;
}

/** Returns the pages asked from the server so far, in order. */
function requestedPages(): string[] {
  return loadPage.mock.calls.map(([page]) => page);
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.useFakeTimers();
  queryClient = new QueryClient({defaultOptions: {queries: {retry: false}}});
  closeScreens = [];
  loadPage.mockReset().mockImplementation(loadSlowly);
});

afterEach(async () => {
  for (const close of closeScreens) {
    await close();
  }
  queryClient.clear();
  onlineManager.setOnline(true);
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe('usePagedQuery', () => {
  it('loads the next page once the first one, which is reloading, came', async () => {
    cacheFirstPage('films');
    const screen = await openScreen('films');

    await screen.loadMore();
    await waitForPages();

    expect(screen.list().data).toEqual(['films 1', 'films 2']);
    expect(requestedPages()).toEqual(['films 1', 'films 2']);
  });

  it('loads the next page again when a reload took its place', async () => {
    const screen = await openScreen('films');
    await waitForPages();

    await screen.loadMore();
    await wait(LOAD_TIME / 2);
    expect(screen.list().isFetchingNextPage).toBe(true);
    await reload('films');
    await waitForPages();

    expect(screen.list().data).toEqual(['films 1', 'films 2']);
    expect(requestedPages()).toEqual(['films 1', 'films 2', 'films 1', 'films 2']);
  });

  it('loads the next page once when asked twice during a reload', async () => {
    cacheFirstPage('films');
    const screen = await openScreen('films');

    await screen.loadMore();
    await screen.loadMore();
    await waitForPages();

    expect(requestedPages()).toEqual(['films 1', 'films 2']);
  });

  it('loads the next page once when asked again while it loads', async () => {
    const screen = await openScreen('films');
    await waitForPages();

    await screen.loadMore();
    await wait(LOAD_TIME / 2);
    await screen.loadMore();
    await waitForPages();

    expect(requestedPages()).toEqual(['films 1', 'films 2']);
  });

  it('loads every page while the end stays in view', async () => {
    cacheFirstPage('films');
    const screen = await openScreen('films', {isEndInView: true});

    await waitForPages();

    expect(screen.list().hasNextPage).toBe(false);
    expect(requestedPages()).toEqual(['films 1', 'films 2', 'films 3']);
  });

  it("doesn't load the first page as a next one", async () => {
    loadPage.mockRejectedValue(new Error('no answer'));
    const screen = await openScreen('films');
    await waitForPages();

    await screen.loadMore();
    await waitForPages();

    expect(requestedPages()).toEqual(['films 1']);
  });

  it("doesn't try again after the next page failed, until asked", async () => {
    const screen = await openScreen('films', {isEndInView: true});
    await wait(LOAD_TIME / 2);
    loadPage.mockRejectedValueOnce(new Error('no answer'));
    await waitForPages();
    expect(screen.list().isFetchNextPageError).toBe(true);
    expect(requestedPages()).toEqual(['films 1', 'films 2']);

    await screen.loadMore();
    await waitForPages();

    expect(screen.list().data).toEqual(['films 1', 'films 2', 'films 3']);
  });

  it("doesn't load the next page after a reload failed", async () => {
    cacheFirstPage('films');
    loadPage.mockImplementation(async () => {
      await new Promise(resolve => {
        setTimeout(resolve, LOAD_TIME);
      });
      throw new Error('no answer');
    });
    const screen = await openScreen('films');

    await screen.loadMore();
    await waitForPages();

    expect(screen.list().data).toEqual(['films 1']);
    expect(requestedPages()).toEqual(['films 1']);
  });

  it('loads the next page once back online, when a reload takes its place', async () => {
    queryClient.setDefaultOptions({queries: {retry: 1, retryDelay: 1}});
    const screen = await openScreen('films');
    await waitForPages();

    // The connection drops while the page loads, which then waits to try again
    loadPage.mockRejectedValueOnce(new Error('Offline'));
    await screen.loadMore();
    onlineManager.setOnline(false);
    await waitForPages();
    expect(queryClient.getQueryState(pagesQuery('films').queryKey)?.fetchStatus).toBe('paused');
    await reload('films');
    await act(() => {
      onlineManager.setOnline(true);
    });
    await waitForPages();

    expect(screen.list().data).toEqual(['films 1', 'films 2']);
  });

  it("doesn't load another page at the next reload, after one that came at once", async () => {
    const screen = await openScreen('films');
    await waitForPages();

    loadPage.mockImplementationOnce(async page => page);
    await screen.loadMore();
    await waitForPages();
    await reload('films');
    await waitForPages();

    expect(screen.list().data).toEqual(['films 1', 'films 2']);
  });

  it('loads nothing more once the screen closed', async () => {
    cacheFirstPage('films');
    const screen = await openScreen('films');

    await screen.loadMore();
    await wait(LOAD_TIME / 2);
    await screen.close();
    await waitForPages();

    expect(requestedPages()).toEqual(['films 1']);
  });

  it('loads no page of a list it left during a reload, which another screen shows', async () => {
    cacheFirstPage('films');
    const otherScreen = await openScreen('films');
    const screen = await openScreen('films');

    await screen.loadMore();
    await wait(LOAD_TIME / 2);
    await screen.show('books');
    await waitForPages();

    expect(otherScreen.list().data).toEqual(['films 1']);
    expect(screen.list().data).toEqual(['books 1']);
    expect(requestedPages()).toEqual(['films 1', 'books 1']);
  });

  it("doesn't try again when the new list fails while another screen shows the former", async () => {
    cacheFirstPage('films');
    await openScreen('films');
    const screen = await openScreen('films');

    await screen.loadMore();
    await wait(LOAD_TIME / 2);
    loadPage.mockRejectedValue(new Error('no answer'));
    await screen.show('books');
    await waitForPages();

    expect(screen.list().isError).toBe(true);
    expect(requestedPages()).toEqual(['films 1', 'books 1']);
  });

  it('loads the next page of the new list only, when the list changes with its end in view', async () => {
    queryClient.setDefaultOptions({queries: {staleTime: Number.POSITIVE_INFINITY}});
    const screen = await openScreen('films', {isEndInView: true});
    // Its second page failed, so its end stays in view without a page loading
    await wait(LOAD_TIME / 2);
    loadPage.mockRejectedValueOnce(new Error('no answer'));
    await waitForPages();
    // As many pages as the former list, so only the list changes for its end
    queryClient.setQueryData(pagesQuery('books').queryKey, {pages: ['books 1'], pageParams: [1]});
    loadPage.mockClear();

    await screen.show('books');
    await waitForPages();

    expect(screen.list().data).toEqual(['books 1', 'books 2', 'books 3']);
    expect(requestedPages()).toEqual(['books 2', 'books 3']);
  });
});
