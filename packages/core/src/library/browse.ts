/**
 * Browse: Users look through the Library's Content of one Content Type, filtered and sorted, as both
 * apps show it.
 */
import {infiniteQueryOptions, type QueryClient, queryOptions} from '@tanstack/react-query';
import {
  browse,
  browseInfiniteQueryKey,
  type ContentType,
  type FilterChoices,
  type Genre,
  type LibraryContent,
  type LibrarySort,
  listFilterChoicesOptions,
  listFilterChoicesQueryKey,
} from '@watchclub/api';
import {useTranslation} from 'react-i18next';
import {usePagedQuery} from '../load-next-page';

/** The Content Types Browse shows, one at a time, in the order of its chips */
export const LIBRARY_CONTENT_TYPES: readonly ContentType[] = [
  'movie',
  'tv_show',
  'sports_event',
  'book',
];

/** The orders Browse shows the Library in, in the order of its sort menu */
export const LIBRARY_SORTS: readonly LibrarySort[] = [
  'recently_added',
  'best_rated',
  'newest',
  'oldest',
  'title',
];

/** The ratings Browse keeps the Content rated at least, besides any rating */
export const MIN_RATINGS = [6, 7, 8] as const;

/** A rating Browse keeps the Content rated at least, out of 10. */
export type MinRating = (typeof MIN_RATINGS)[number];

/** The Content Type, filters and sort Browse shows. An empty filter keeps everything. */
export interface BrowseQuery {
  contentType: ContentType;
  /** Keeps the Content with any of these genres */
  genres: readonly Genre[];
  /** Keeps the Content released in any of these decades, each its first year, such as 1990 */
  decades: readonly number[];
  /** Keeps the Content in any of these original languages, as ISO 639-1 codes such as `fr` */
  originalLanguages: readonly string[];
  /** Keeps the Content rated at least this */
  minRating: MinRating | null;
  /** Whether it keeps only the Content the User hasn't watched, or is in the middle of */
  notWatched: boolean;
  /** Whether it keeps only the Content other Users recommended to the User */
  recommended: boolean;
  sort: LibrarySort;
}

/** The filters whose choices depend on the Content Type, all off */
const NO_CONTENT_TYPE_FILTERS = {
  genres: [],
  decades: [],
  originalLanguages: [],
  minRating: null,
} as const satisfies Partial<BrowseQuery>;

/** Every filter, all off */
const NO_FILTERS = {
  ...NO_CONTENT_TYPE_FILTERS,
  notWatched: false,
  recommended: false,
} as const satisfies Partial<BrowseQuery>;

/** Browse as it first opens: Movies, without filters, the latest added first */
export const DEFAULT_BROWSE_QUERY: BrowseQuery = {
  contentType: 'movie',
  ...NO_FILTERS,
  sort: 'recently_added',
};

/**
 * Every genre, as keys, which tells a genre from other text, such as a URL's. A record, so that a
 * genre the API adds fails to compile until it's here
 */
const GENRES: Record<Genre, true> = {
  action: true,
  adventure: true,
  animation: true,
  comedy: true,
  crime: true,
  documentary: true,
  drama: true,
  family: true,
  fantasy: true,
  history: true,
  horror: true,
  kids: true,
  music: true,
  mystery: true,
  news: true,
  politics: true,
  reality: true,
  romance: true,
  // biome-ignore lint/style/useNamingConvention: the API's genres are snake_case
  science_fiction: true,
  soap: true,
  talk: true,
  thriller: true,
  // biome-ignore lint/style/useNamingConvention: the API's genres are snake_case
  tv_movie: true,
  war: true,
  western: true,
};

/** Returns whether `value` is a genre. */
function isGenre(value: unknown): value is Genre {
  return typeof value === 'string' && Object.hasOwn(GENRES, value);
}

/**
 * Returns the query that loosely typed values describe, such as a URL's text, without the values
 * that can't be part of one. A list may be a single value. What they leave out is as in
 * `DEFAULT_BROWSE_QUERY`.
 */
export function parseBrowseQuery(values: Record<string, unknown>): BrowseQuery {
  const list = (value: unknown): unknown[] => {
    if (Array.isArray(value)) {
      return value;
    }
    return value === undefined ? [] : [value];
  };
  const isOn = (value: unknown): boolean => value === true || value === 'true';
  return {
    contentType: LIBRARY_CONTENT_TYPES.find(type => type === values.contentType) ?? 'movie',
    genres: list(values.genres).filter(genre => isGenre(genre)),
    decades: list(values.decades)
      .map(decade => Number(decade))
      .filter(decade => Number.isInteger(decade) && decade > 0 && decade % 10 === 0),
    originalLanguages: list(values.originalLanguages).filter(
      (language): language is string => typeof language === 'string' && language !== '',
    ),
    minRating: MIN_RATINGS.find(rating => rating === Number(values.minRating)) ?? null,
    notWatched: isOn(values.notWatched),
    recommended: isOn(values.recommended),
    sort: LIBRARY_SORTS.find(sort => sort === values.sort) ?? DEFAULT_BROWSE_QUERY.sort,
  };
}

/**
 * The time Browse's pages stay in the cache once no screen shows them, in milliseconds: 4 hours, so
 * that coming back after a film lands on the same poster
 */
const UNUSED_PAGES_KEPT_MS = 4 * 60 * 60 * 1000;

/** The Content the first page starts after: none */
const FIRST_PAGE_AFTER: string | null = null;

/**
 * Returns the query of Browse's posters, loaded page by page, each after the last Content of the
 * page before. A Content shows once, though it can come again on a later page when its place in the
 * order changes in between, such as with a new rating. One that the User watches meanwhile stays
 * until the pages load again, even when they only show what's not watched.
 */
export function libraryQuery(query: BrowseQuery) {
  // biome-ignore-start lint/style/useNamingConvention: the API's parameters are snake_case
  const options = {
    query: {
      content_type: query.contentType,
      genres: [...query.genres],
      decades: [...query.decades],
      original_languages: [...query.originalLanguages],
      min_rating: query.minRating ?? undefined,
      not_watched: query.notWatched,
      recommended: query.recommended,
      sort: query.sort,
    },
  };
  // biome-ignore-end lint/style/useNamingConvention: the API's parameters are snake_case
  return infiniteQueryOptions({
    queryKey: browseInfiniteQueryKey(options),
    queryFn: async ({pageParam, signal}) => {
      const {data} = await browse({
        query: {...options.query, after: pageParam ?? undefined},
        signal,
        throwOnError: true,
      });
      return data;
    },
    initialPageParam: FIRST_PAGE_AFTER,
    getNextPageParam: lastPage => lastPage.next_after,
    gcTime: UNUSED_PAGES_KEPT_MS,
    select: data => ({
      contents: uniqueContents(data.pages.flatMap(page => page.contents)),
      pages: data.pages.length,
    }),
  });
}

/** Returns the contents without the ones that came again, each where it first came. */
function uniqueContents(contents: LibraryContent[]): LibraryContent[] {
  const ids = new Set<string>();
  return contents.filter(content => {
    if (ids.has(content.id)) {
      return false;
    }
    ids.add(content.id);
    return true;
  });
}

/** The progress of Browse's first page. */
export type LibraryStatus = 'loading' | 'failed' | 'done';

/** The Library's Content that Browse shows, as a screen draws it. */
export interface Library {
  status: LibraryStatus;
  /** The Content of the pages loaded so far, in the sort's order */
  contents: LibraryContent[];
  /** Whether more pages are left to load */
  hasMore: boolean;
  /**
   * The number of pages loaded so far. Screens that load pages while the end of the list is in view
   * watch it to load the next one
   */
  loadedPages: number;
  /**
   * Loads the next page, unless there's none or one is loading. While the list reloads, the next
   * page loads after it. The same function until the query changes
   */
  loadMore: () => void;
  /** Loads the first page again, after it failed */
  retry: () => void;
}

/** Returns the Library's Content that matches the query, which loads more as the User scrolls. */
export function useLibrary(query: BrowseQuery): Library {
  const library = usePagedQuery(libraryQuery(query));
  return {
    status: library.data ? 'done' : library.isError ? 'failed' : 'loading',
    contents: library.data?.contents ?? [],
    hasMore: library.hasNextPage,
    loadedPages: library.data?.pages ?? 0,
    loadMore: library.loadMore,
    retry: () => {
      void library.refetch();
    },
  };
}

/**
 * Returns the query of the genres, decades and original languages the Library's Content of the
 * Content Type has, which Browse offers to filter it by.
 */
export function filterChoicesQuery(contentType: ContentType) {
  // biome-ignore lint/style/useNamingConvention: the API's parameters are snake_case
  return queryOptions(listFilterChoicesOptions({query: {content_type: contentType}}));
}

/**
 * Reloads Browse's pages and the choices of its filters, after the Library changed, such as when a
 * Media File was matched by hand, or as Browse comes back into view in the mobile app, whose tabs
 * stay loaded rather than opening again.
 */
export async function reloadLibrary(queryClient: QueryClient): Promise<void> {
  // A key of only the Content Type matches its queries of every filter and sort
  await Promise.all(
    LIBRARY_CONTENT_TYPES.flatMap(contentType => [
      queryClient.invalidateQueries({
        // biome-ignore lint/style/useNamingConvention: the API's parameters are snake_case
        queryKey: browseInfiniteQueryKey({query: {content_type: contentType}}),
      }),
      queryClient.invalidateQueries({
        // biome-ignore lint/style/useNamingConvention: the API's parameters are snake_case
        queryKey: listFilterChoicesQueryKey({query: {content_type: contentType}}),
      }),
    ]),
  );
}

/**
 * Returns the query of another Content Type, with the same sort. Of the filters, only Not watched
 * and Recommended by friends stay on, as each Content Type has its own choices of the others.
 */
export function changeContentType(query: BrowseQuery, contentType: ContentType): BrowseQuery {
  return {...query, ...NO_CONTENT_TYPE_FILTERS, contentType};
}

/** Returns the query without its filters, with the same Content Type and sort. */
export function clearFilters(query: BrowseQuery): BrowseQuery {
  return {...query, ...NO_FILTERS};
}

/** Returns whether a filter is on. */
export function isFiltered(query: BrowseQuery): boolean {
  return query.notWatched || query.recommended || countMoreFilters(query) > 0;
}

/**
 * Returns the number of kinds of filters that are on, such as 2 for genres and a rating, besides
 * Not watched and Recommended by friends, which have their own buttons.
 */
export function countMoreFilters(query: BrowseQuery): number {
  const kindsOn = [
    query.genres.length > 0,
    query.decades.length > 0,
    query.originalLanguages.length > 0,
    query.minRating !== null,
  ];
  return kindsOn.filter(isOn => isOn).length;
}

/** Returns the choices with `choice` on when it was off, and off when it was on. */
export function toggleChoice<T>(choices: readonly T[], choice: T): T[] {
  return choices.includes(choice) ? choices.filter(each => each !== choice) : [...choices, choice];
}

/** Returns whether Browse offers to filter the Content Type by rating: only Movies and TV Shows have one. */
export function hasRatings(contentType: ContentType): boolean {
  return contentType === 'movie' || contentType === 'tv_show';
}

/**
 * Returns whether Browse has filters to offer for the Content Type besides Not watched and
 * Recommended by friends: a rating, or the choices its Content in the Library has, which a Content
 * Type the Library has none of lacks.
 */
export function hasMoreFilters(contentType: ContentType, choices: FilterChoices): boolean {
  return (
    hasRatings(contentType) ||
    choices.genres.length > 0 ||
    choices.decades.length > 0 ||
    choices.original_languages.length > 0
  );
}

/** Returns the name of each Content Type of Browse's chips in the app's language, such as "TV shows". */
export function useLibraryContentTypeNames(): Record<ContentType, string> {
  const {t} = useTranslation('core');
  return {
    movie: t($ => $.core.browse.contentTypes.movie),
    // biome-ignore-start lint/style/useNamingConvention: the API's Content Types are snake_case
    tv_show: t($ => $.core.browse.contentTypes.tvShow),
    sports_event: t($ => $.core.browse.contentTypes.sportsEvent),
    // biome-ignore-end lint/style/useNamingConvention: the API's Content Types are snake_case
    book: t($ => $.core.browse.contentTypes.book),
  };
}

/**
 * Returns the label of the button that hides what the User watched: "Not watched", or "Not read"
 * for Books.
 */
export function useNotWatchedLabel(contentType: ContentType): string {
  const {t} = useTranslation('core');
  return contentType === 'book' ? t($ => $.core.browse.notRead) : t($ => $.core.browse.notWatched);
}

/** Returns the name of each order in the app's language, such as "Title, A to Z". */
export function useLibrarySortNames(): Record<LibrarySort, string> {
  const {t} = useTranslation('core');
  return {
    // biome-ignore-start lint/style/useNamingConvention: the API's sorts are snake_case
    recently_added: t($ => $.core.browse.sorts.recentlyAdded),
    best_rated: t($ => $.core.browse.sorts.bestRated),
    // biome-ignore-end lint/style/useNamingConvention: the API's sorts are snake_case
    newest: t($ => $.core.browse.sorts.newest),
    oldest: t($ => $.core.browse.sorts.oldest),
    title: t($ => $.core.browse.sorts.title),
  };
}

/** The title and description Browse shows when the Library has no Content of a Content Type. */
export interface EmptyLibraryText {
  title: string;
  description: string;
}

/**
 * Returns what Browse says when the Library has no Content of the Content Type: it invites the User
 * to request some.
 */
export function useEmptyLibraryText(contentType: ContentType): EmptyLibraryText {
  const {t} = useTranslation('core');
  switch (contentType) {
    case 'movie':
      return {
        title: t($ => $.core.browse.empty, {context: 'movie'}),
        description: t($ => $.core.browse.emptyDescription, {context: 'movie'}),
      };
    case 'tv_show':
      return {
        title: t($ => $.core.browse.empty, {context: 'tvShow'}),
        description: t($ => $.core.browse.emptyDescription, {context: 'tvShow'}),
      };
    case 'sports_event':
      return {
        title: t($ => $.core.browse.empty, {context: 'sportsEvent'}),
        description: t($ => $.core.browse.emptyDescription, {context: 'sportsEvent'}),
      };
    case 'book':
      return {
        title: t($ => $.core.browse.empty, {context: 'book'}),
        description: t($ => $.core.browse.emptyDescription, {context: 'book'}),
      };
  }
}
