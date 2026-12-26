import {hashKey, InfiniteQueryObserver} from '@tanstack/react-query';
import {client, type LibraryContent, type LibraryPage} from '@watchclub/api';
import {afterEach, describe, expect, it, vi} from 'vitest';
import {
  type BrowseQuery,
  changeContentType,
  clearFilters,
  countMoreFilters,
  DEFAULT_BROWSE_QUERY,
  hasMoreFilters,
  isFiltered,
  libraryQuery,
  parseBrowseQuery,
  toggleChoice,
} from '../../src/library/browse';
import {createQueryClient} from '../../src/query-client';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

/** Returns the Movie with this ID, as Browse lists it. */
function movie(id: string): LibraryContent {
  return {
    id,
    // biome-ignore-start lint/style/useNamingConvention: the API uses snake_case field names
    content_type: 'movie',
    external_id: id,
    title: `Movie ${id}`,
    poster: null,
    release_date: null,
    rating: null,
    original_language: null,
    recommenders: [],
    // biome-ignore-end lint/style/useNamingConvention: the API uses snake_case field names
  };
}

/** Answers each page with the one after its `after` parameter, and returns the URLs it got. */
function answerPages(pages: Record<string, LibraryPage>): URL[] {
  const urls: URL[] = [];
  vi.stubGlobal('fetch', (request: Request) => {
    const url = new URL(request.url);
    urls.push(url);
    return Promise.resolve(Response.json(pages[url.searchParams.get('after') ?? 'first']));
  });
  return urls;
}

afterEach(() => {
  vi.unstubAllGlobals();
});

/** Browse's Books, filtered by every kind of filter. */
const FILTERED: BrowseQuery = {
  contentType: 'book',
  genres: ['drama', 'comedy'],
  decades: [1990],
  originalLanguages: ['fr'],
  minRating: 7,
  notWatched: true,
  recommended: true,
  sort: 'title',
};

describe('libraryQuery', () => {
  it('loads each page after the last Content of the one before, and lists each Content once', async () => {
    // biome-ignore-start lint/style/useNamingConvention: the API uses snake_case field names
    const urls = answerPages({
      first: {contents: [movie('1'), movie('2')], next_after: '2'},
      '2': {contents: [movie('2'), movie('3')], next_after: null},
    });
    // biome-ignore-end lint/style/useNamingConvention: the API uses snake_case field names
    const observer = new InfiniteQueryObserver(createQueryClient(), libraryQuery(FILTERED));
    const unsubscribe = observer.subscribe(() => undefined);

    await vi.waitFor(() => {
      expect(observer.getCurrentResult().data).toEqual({
        contents: [movie('1'), movie('2')],
        pages: 1,
      });
    });
    await observer.fetchNextPage();

    const result = observer.getCurrentResult();
    expect(result.data).toEqual({contents: [movie('1'), movie('2'), movie('3')], pages: 2});
    expect(result.hasNextPage).toBe(false);
    expect(urls.map(url => url.search)).toEqual([
      '?content_type=book&genres=drama&genres=comedy&decades=1990&original_languages=fr&min_rating=7&not_watched=true&recommended=true&sort=title',
      '?content_type=book&genres=drama&genres=comedy&decades=1990&original_languages=fr&min_rating=7&not_watched=true&recommended=true&sort=title&after=2',
    ]);
    unsubscribe();
  });

  it('caches what was recommended to the User apart from the rest', () => {
    const everything = libraryQuery(DEFAULT_BROWSE_QUERY);
    const recommended = libraryQuery({...DEFAULT_BROWSE_QUERY, recommended: true});
    expect(hashKey(recommended.queryKey)).not.toBe(hashKey(everything.queryKey));
  });
});

describe('parseBrowseQuery', () => {
  it('reads a query', () => {
    expect(parseBrowseQuery({...FILTERED})).toEqual(FILTERED);
  });

  it("reads a URL's text, where a list may be a single value", () => {
    expect(
      parseBrowseQuery({
        contentType: 'book',
        genres: ['drama', 'comedy'],
        decades: '1990',
        originalLanguages: 'fr',
        minRating: '7',
        notWatched: 'true',
        recommended: 'true',
        sort: 'title',
      }),
    ).toEqual(FILTERED);
  });

  it('leaves out the values that can’t be part of a query', () => {
    expect(
      parseBrowseQuery({
        contentType: 'podcast',
        genres: ['drama', 'nouvelle_vague', 3],
        decades: ['1990', '1995', '', 'later'],
        originalLanguages: ['fr', ''],
        minRating: '9',
        notWatched: 'yes',
        recommended: '1',
        sort: 'popular',
      }),
    ).toEqual({
      ...DEFAULT_BROWSE_QUERY,
      genres: ['drama'],
      decades: [1990],
      originalLanguages: ['fr'],
    });
  });
});

describe('the filters', () => {
  it('clear with the Content Type but for Not watched and Recommended, and keep the sort', () => {
    expect(changeContentType(FILTERED, 'movie')).toEqual({
      ...DEFAULT_BROWSE_QUERY,
      notWatched: true,
      recommended: true,
      sort: 'title',
    });
    expect(clearFilters(FILTERED)).toEqual({
      ...DEFAULT_BROWSE_QUERY,
      contentType: 'book',
      sort: 'title',
    });
  });

  it('count the kinds that are on, without Not watched and Recommended', () => {
    expect(countMoreFilters(FILTERED)).toBe(4);
    expect(countMoreFilters({...DEFAULT_BROWSE_QUERY, genres: ['drama', 'comedy']})).toBe(1);
    expect(countMoreFilters({...DEFAULT_BROWSE_QUERY, notWatched: true})).toBe(0);
    expect(countMoreFilters({...DEFAULT_BROWSE_QUERY, recommended: true})).toBe(0);
  });

  it('are on with any of them, Not watched and Recommended included', () => {
    expect(isFiltered({...DEFAULT_BROWSE_QUERY, notWatched: true})).toBe(true);
    expect(isFiltered({...DEFAULT_BROWSE_QUERY, recommended: true})).toBe(true);
    expect(isFiltered({...DEFAULT_BROWSE_QUERY, minRating: 7})).toBe(true);
    expect(isFiltered({...DEFAULT_BROWSE_QUERY, sort: 'title'})).toBe(false);
  });

  it('are none for a Content Type without a rating, whose Library has no choices', () => {
    // biome-ignore lint/style/useNamingConvention: the API uses snake_case field names
    const noChoices = {genres: [], decades: [], original_languages: []};
    expect(hasMoreFilters('book', noChoices)).toBe(false);
    expect(hasMoreFilters('book', {...noChoices, decades: [1960]})).toBe(true);
    expect(hasMoreFilters('movie', noChoices)).toBe(true);
  });

  it('turn a choice on, then off', () => {
    expect(toggleChoice(['drama'], 'comedy')).toEqual(['drama', 'comedy']);
    expect(toggleChoice(['drama', 'comedy'], 'drama')).toEqual(['comedy']);
  });
});
