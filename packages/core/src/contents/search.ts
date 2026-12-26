/**
 * Content search: the Movies and TV Shows, the Sports Events, or the Books, that match what a User
 * types, in the Library or not, as both apps show them.
 */
import {infiniteQueryOptions, useInfiniteQuery} from '@tanstack/react-query';
import {type SearchResult, type SearchScope, searchInfiniteOptions} from '@watchclub/api';
import {useCallback, useEffect, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {useInstanceName} from '../instance';

/** The pause in typing after which a search starts, in milliseconds */
const TYPING_PAUSE = 300;

/** Every search scope, in the order the apps list them */
export const SEARCH_SCOPES: readonly SearchScope[] = [
  'movies_and_tv_shows',
  'sports_events',
  'books',
];

/** The filters of a search: one scope, and only the Library's Content when `inLibrary` is on. */
export interface SearchFilters {
  scope: SearchScope;
  inLibrary: boolean;
}

/** The filters a search starts with: Movies and TV Shows, in the Library or not */
export const DEFAULT_SEARCH_FILTERS: SearchFilters = {
  scope: 'movies_and_tv_shows',
  inLibrary: false,
};

/**
 * Returns the filters that loosely typed values describe, such as a URL's text. What they leave out
 * is as in `DEFAULT_SEARCH_FILTERS`.
 */
export function parseSearchFilters(values: Record<string, unknown>): SearchFilters {
  return {
    scope: SEARCH_SCOPES.find(scope => scope === values.scope) ?? DEFAULT_SEARCH_FILTERS.scope,
    inLibrary: values.inLibrary === true || values.inLibrary === 'true',
  };
}

/**
 * Returns the query of a search's results, loaded page by page, which every screen that shows them
 * shares. It doesn't run for a blank query. A result shows once, though it can come again on a
 * later page when the ranking changes in between.
 */
export function searchQuery(query: string, {scope, inLibrary}: SearchFilters) {
  const trimmed = query.trim();
  return infiniteQueryOptions({
    // biome-ignore lint/style/useNamingConvention: the API's parameters are snake_case
    ...searchInfiniteOptions({query: {query: trimmed, scope, in_library: inLibrary}}),
    initialPageParam: 1,
    getNextPageParam: lastPage => lastPage.next_page,
    select: data => ({
      results: uniqueResults(data.pages.flatMap(page => page.results)),
      pages: data.pages.length,
    }),
    enabled: trimmed !== '',
  });
}

/** The progress of a search. */
export type SearchStatus =
  /** Nothing to search for, as the query is blank */
  | 'idle'
  | 'loading'
  /** The first page failed to load */
  | 'failed'
  /** The first page loaded, with results or none */
  | 'done';

/** A search, as a screen shows it. */
export interface Search {
  status: SearchStatus;
  /** The results of the pages loaded so far, most relevant first */
  results: SearchResult[];
  /** Whether more pages of results are left to load */
  hasMore: boolean;
  /**
   * The number of pages loaded so far, which grows with each page, even one without new results.
   * Screens that load pages while the end of the list is in view watch it to load the next one
   */
  loadedPages: number;
  /**
   * Loads the next page, unless there's none or one is loading. The first page isn't a next one: it
   * loads by itself, and `retry` loads it again. The same function until `hasMore` changes
   */
  loadMore: () => void;
  /** Loads the first page again, after it failed */
  retry: () => void;
}

/** Returns the search for `query` with the filters, such as the ones of the search page's URL. */
export function useSearch(query: string, filters: SearchFilters): Search {
  const search = useInfiniteQuery(searchQuery(query, filters));
  const {fetchNextPage, hasNextPage} = search;
  const loadMore = useCallback(() => {
    // Without any page, TanStack Query would load the first one, even for a blank query
    if (hasNextPage) {
      // Leaves a page that's loading as it is, rather than loading it again
      void fetchNextPage({cancelRefetch: false});
    }
  }, [fetchNextPage, hasNextPage]);
  const status: SearchStatus =
    query.trim() === '' ? 'idle' : search.data ? 'done' : search.isError ? 'failed' : 'loading';
  return {
    status,
    results: search.data?.results ?? [],
    hasMore: hasNextPage,
    loadedPages: search.data?.pages ?? 0,
    loadMore,
    retry: () => {
      void search.refetch();
    },
  };
}

/** Returns the name of each search scope in the app's language, such as "Books". */
export function useSearchScopeNames(): Record<SearchScope, string> {
  const {t} = useTranslation('core');
  return {
    // biome-ignore-start lint/style/useNamingConvention: the API's search scopes are snake_case
    movies_and_tv_shows: t($ => $.core.search.scopes.moviesAndTvShows),
    sports_events: t($ => $.core.search.scopes.sportsEvents),
    books: t($ => $.core.search.scopes.books),
    // biome-ignore-end lint/style/useNamingConvention: the API's search scopes are snake_case
  };
}

/** Returns the hint a search with the filters shows before the User types, in the app's language. */
export function useSearchHint({scope, inLibrary}: SearchFilters): string {
  const {t} = useTranslation('core');
  const instanceName = useInstanceName();
  if (inLibrary) {
    return t($ => $.core.search.hint, {context: 'inLibrary', name: instanceName});
  }
  switch (scope) {
    case 'movies_and_tv_shows':
      return t($ => $.core.search.hint, {context: 'moviesAndTvShows', name: instanceName});
    case 'sports_events':
      return t($ => $.core.search.hint, {context: 'sportsEvents'});
    case 'books':
      return t($ => $.core.search.hint, {context: 'books'});
  }
}

/**
 * Returns the details a search result shows after its Content Type, when it has them: a Sports
 * Event's day, as `language`, such as `fr-FR`, writes it, or the year of other Content, then its
 * creators, such as a Book's authors or a Sports Event's league.
 */
export function searchResultDetails(result: SearchResult, language: string): string[] {
  const details: string[] = [];
  if (result.date !== null) {
    // A date and time without a time zone is in the device's, which formats it, so the day stays
    const midnight = new Date(`${result.date}T00:00`);
    // Only Sports Events need their day to tell them apart
    details.push(
      result.content_type === 'sports_event'
        ? midnight.toLocaleDateString(language, {year: 'numeric', month: 'short', day: 'numeric'})
        : String(midnight.getFullYear()),
    );
  }
  if (result.creators.length > 0) {
    details.push(result.creators.join(', '));
  }
  return details;
}

/**
 * Returns the text a User types into a search field, once they pause, so that a search doesn't
 * start on every key.
 */
export function useTypedQuery(text: string): string {
  const [query, setQuery] = useState(text);
  useEffect(() => {
    const timeout = setTimeout(() => {
      setQuery(text);
    }, TYPING_PAUSE);
    return () => {
      clearTimeout(timeout);
    };
  }, [text]);
  return query;
}

/** Returns the results without the ones already listed. */
function uniqueResults(results: SearchResult[]): SearchResult[] {
  const seen = new Set<string>();
  return results.filter(result => {
    const key = `${result.content_type}/${result.external_id}`;
    if (seen.has(key)) {
      return false;
    }
    seen.add(key);
    return true;
  });
}
