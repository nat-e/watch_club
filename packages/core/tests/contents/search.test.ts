import {InfiniteQueryObserver, type QueryClient} from '@tanstack/react-query';
import {client, type SearchResult, type SearchResults} from '@watchclub/api';
import {afterEach, describe, expect, it, vi} from 'vitest';
import {
  DEFAULT_SEARCH_FILTERS,
  parseSearchFilters,
  type SearchFilters,
  searchQuery,
  searchResultDetails,
  useSearch,
} from '../../src/contents/search';
import {createQueryClient} from '../../src/query-client';

// Lets the tests call `useSearch` outside a component, for a screen that shows it once
const screen = vi.hoisted((): {queryClient?: QueryClient} => ({}));
vi.mock('react', async importOriginal => ({
  ...(await importOriginal<typeof import('react')>()),
  useCallback: (callback: unknown) => callback,
}));
vi.mock('@tanstack/react-query', async importOriginal => {
  const original = await importOriginal<typeof import('@tanstack/react-query')>();
  return {
    ...original,
    useInfiniteQuery: (query: ReturnType<typeof searchQuery>) =>
      new original.InfiniteQueryObserver(
        screen.queryClient ?? new original.QueryClient(),
        query,
      ).getCurrentResult(),
  };
});

client.setConfig({baseUrl: 'https://watchclub.example.com'});

/** The filters that keep Books, in the Library or not */
const BOOKS: SearchFilters = {scope: 'books', inLibrary: false};

/** Returns a search result for the Movie with this External ID. */
function movie(externalId: number): SearchResult {
  return {
    // biome-ignore-start lint/style/useNamingConvention: the API uses snake_case field names
    content_type: 'movie',
    external_id: String(externalId),
    title: `Movie ${externalId}`,
    date: '2003-10-08',
    overview: null,
    poster: null,
    creators: [],
    // biome-ignore-end lint/style/useNamingConvention: the API uses snake_case field names
  };
}

/** Answers each search with the page of its `page` parameter, and returns the URLs it got. */
function answerPages(pages: Record<string, SearchResults>): URL[] {
  const urls: URL[] = [];
  vi.stubGlobal('fetch', (request: Request) => {
    const url = new URL(request.url);
    urls.push(url);
    return Promise.resolve(Response.json(pages[url.searchParams.get('page') ?? '']));
  });
  return urls;
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('searchQuery', () => {
  it('loads the pages of the trimmed query, and lists each result once', async () => {
    // biome-ignore-start lint/style/useNamingConvention: the API uses snake_case field names
    const urls = answerPages({
      '1': {results: [movie(1), movie(2)], next_page: 2},
      '2': {results: [movie(2), movie(3)], next_page: null},
    });
    // biome-ignore-end lint/style/useNamingConvention: the API uses snake_case field names
    const observer = new InfiniteQueryObserver(createQueryClient(), searchQuery(' adélie ', BOOKS));
    const unsubscribe = observer.subscribe(() => undefined);

    await vi.waitFor(() => {
      expect(observer.getCurrentResult().data).toEqual({results: [movie(1), movie(2)], pages: 1});
    });
    await observer.fetchNextPage();

    const result = observer.getCurrentResult();
    expect(result.data).toEqual({results: [movie(1), movie(2), movie(3)], pages: 2});
    expect(result.hasNextPage).toBe(false);
    expect(urls.map(url => url.searchParams.get('query'))).toEqual(['adélie', 'adélie']);
    expect(urls.map(url => url.searchParams.get('scope'))).toEqual(['books', 'books']);
    unsubscribe();
  });

  it("doesn't search for a blank query", () => {
    expect(searchQuery('  ', BOOKS).enabled).toBe(false);
  });

  it('asks for the Content in the Library when the filter is on, and caches it apart', async () => {
    const urls: URL[] = [];
    vi.stubGlobal('fetch', (request: Request) => {
      const url = new URL(request.url);
      urls.push(url);
      const results = url.searchParams.get('in_library') === 'true' ? [movie(1)] : [];
      // biome-ignore lint/style/useNamingConvention: the API uses snake_case field names
      return Promise.resolve(Response.json({results, next_page: null}));
    });
    const queryClient = createQueryClient();
    const everywhere = searchQuery('adélie', BOOKS);
    const inLibrary = searchQuery('adélie', {...BOOKS, inLibrary: true});

    await queryClient.fetchInfiniteQuery(everywhere);
    await queryClient.fetchInfiniteQuery(inLibrary);

    expect(urls.map(url => url.searchParams.get('in_library'))).toEqual(['false', 'true']);
    expect(queryClient.getQueryData(everywhere.queryKey)?.pages[0]?.results).toEqual([]);
    expect(queryClient.getQueryData(inLibrary.queryKey)?.pages[0]?.results).toEqual([movie(1)]);
  });
});

describe('useSearch', () => {
  it('loads the next page once the first one loaded, until the last', async () => {
    // biome-ignore-start lint/style/useNamingConvention: the API uses snake_case field names
    const urls = answerPages({
      '1': {results: [movie(1)], next_page: 2},
      '2': {results: [movie(2)], next_page: null},
    });
    // biome-ignore-end lint/style/useNamingConvention: the API uses snake_case field names
    screen.queryClient = createQueryClient();
    await screen.queryClient.fetchInfiniteQuery(searchQuery('adélie', BOOKS));

    useSearch('adélie', BOOKS).loadMore();
    await vi.waitFor(() => {
      expect(useSearch('adélie', BOOKS).results).toEqual([movie(1), movie(2)]);
    });
    useSearch('adélie', BOOKS).loadMore();

    expect(screen.queryClient.isFetching()).toBe(0);
    expect(urls.map(url => url.searchParams.get('page'))).toEqual(['1', '2']);
  });

  it("doesn't load the first page as the next one, after it failed or for a blank query", async () => {
    // The API's own errors aren't tried again
    const fetchFailure = vi.fn(() =>
      Promise.resolve(Response.json({code: 'internal', message: ''}, {status: 500})),
    );
    vi.stubGlobal('fetch', fetchFailure);
    screen.queryClient = createQueryClient();
    await screen.queryClient.prefetchInfiniteQuery(searchQuery('adélie', BOOKS));
    expect(useSearch('adélie', BOOKS).status).toBe('failed');

    useSearch('adélie', BOOKS).loadMore();
    useSearch('  ', BOOKS).loadMore();

    expect(screen.queryClient.isFetching()).toBe(0);
    expect(fetchFailure).toHaveBeenCalledOnce();
  });
});

describe('parseSearchFilters', () => {
  it("reads a URL's text", () => {
    const filters: SearchFilters = {scope: 'sports_events', inLibrary: true};

    expect(parseSearchFilters({scope: 'sports_events', inLibrary: 'true'})).toEqual(filters);
    expect(parseSearchFilters({scope: 'sports_events', inLibrary: true})).toEqual(filters);
  });

  it("falls back to the defaults for what's missing or can't be a filter", () => {
    expect(parseSearchFilters({})).toEqual(DEFAULT_SEARCH_FILTERS);
    expect(parseSearchFilters({scope: 'podcasts', inLibrary: 'yes'})).toEqual(
      DEFAULT_SEARCH_FILTERS,
    );
  });
});

describe('searchResultDetails', () => {
  it('gives the year, then the creators', () => {
    const book: SearchResult = {
      ...movie(1),
      // biome-ignore lint/style/useNamingConvention: the API uses snake_case field names
      content_type: 'book',
      date: '1973-01-01',
      creators: ['Rémi Castellane', 'Hugo Berthier'],
    };

    expect(searchResultDetails(book, 'en-US')).toEqual(['1973', 'Rémi Castellane, Hugo Berthier']);
  });

  it("gives a Sports Event's day in the language, then its league", () => {
    const sportsEvent: SearchResult = {
      ...movie(1),
      // biome-ignore lint/style/useNamingConvention: the API uses snake_case field names
      content_type: 'sports_event',
      date: '2024-11-09',
      creators: ['Boxing'],
    };

    expect(searchResultDetails(sportsEvent, 'en-US')).toEqual(['Nov 9, 2024', 'Boxing']);
    expect(searchResultDetails(sportsEvent, 'fr-FR')).toEqual(['9 nov. 2024', 'Boxing']);
  });

  it('leaves out what the result lacks', () => {
    expect(searchResultDetails({...movie(1), date: null}, 'en-US')).toEqual([]);
  });
});
