/**
 * Content search: the Movies, the TV Shows, the Sports Events or the Books that match what a User
 * types, in the Library or not, as both apps show them.
 */
import {infiniteQueryOptions} from '@tanstack/react-query';
import {type ContentType, type SearchResult, searchInfiniteOptions} from '@watchclub/api';
import {useEffect, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {useInstanceName} from '../instance';
import {usePagedQuery} from '../load-next-page';
import {CONTENT_TYPES} from './content';

/** The pause in typing after which a search starts, in milliseconds */
const TYPING_PAUSE = 300;

/** The filters of a search: one Content Type, and only the Library's Content when `inLibrary` is on. */
export interface SearchFilters {
  contentType: ContentType;
  inLibrary: boolean;
}

/** The filters a search starts with, unless Browse opens it: Movies, in the Library or not */
export const DEFAULT_SEARCH_FILTERS: SearchFilters = {
  contentType: 'movie',
  inLibrary: false,
};

/** Returns whether two searches have the same filters. */
export function areSameSearchFilters(one: SearchFilters, other: SearchFilters): boolean {
  return one.contentType === other.contentType && one.inLibrary === other.inLibrary;
}

/**
 * Returns the filters that loosely typed values describe, such as a URL's text. What they leave out
 * is as in `DEFAULT_SEARCH_FILTERS`.
 */
export function parseSearchFilters(values: Record<string, unknown>): SearchFilters {
  return {
    contentType:
      CONTENT_TYPES.find(type => type === values.contentType) ?? DEFAULT_SEARCH_FILTERS.contentType,
    inLibrary: values.inLibrary === true || values.inLibrary === 'true',
  };
}

/**
 * Returns the query of a search's results, loaded page by page, which every screen that shows them
 * shares. It doesn't run for a blank query. A result shows once, though it can come again on a
 * later page when the ranking changes in between.
 */
export function searchQuery(query: string, {contentType, inLibrary}: SearchFilters) {
  const trimmed = query.trim();
  return infiniteQueryOptions({
    ...searchInfiniteOptions({
      // biome-ignore lint/style/useNamingConvention: the API's parameters are snake_case
      query: {query: trimmed, content_type: contentType, in_library: inLibrary},
    }),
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
   * Loads the next page, unless there's none or one is loading. While the list reloads, the next
   * page loads after it. The same function until the search changes
   */
  loadMore: () => void;
  /** Loads the first page again, after it failed */
  retry: () => void;
}

/** Returns the search for `query` with the filters, such as the ones of the search page's URL. */
export function useSearch(query: string, filters: SearchFilters): Search {
  const search = usePagedQuery(searchQuery(query, filters));
  const status: SearchStatus =
    query.trim() === '' ? 'idle' : search.data ? 'done' : search.isError ? 'failed' : 'loading';
  return {
    status,
    results: search.data?.results ?? [],
    hasMore: search.hasNextPage,
    loadedPages: search.data?.pages ?? 0,
    loadMore: search.loadMore,
    retry: () => {
      void search.refetch();
    },
  };
}

/** Returns the hint a search with the filters shows before the User types, in the app's language. */
export function useSearchHint({contentType, inLibrary}: SearchFilters): string {
  const {t} = useTranslation('core');
  const instanceName = useInstanceName();
  if (inLibrary) {
    return t($ => $.core.search.hint, {context: 'inLibrary', name: instanceName});
  }
  switch (contentType) {
    case 'movie':
      return t($ => $.core.search.hint, {context: 'movie', name: instanceName});
    case 'tv_show':
      return t($ => $.core.search.hint, {context: 'tvShow', name: instanceName});
    case 'sports_event':
      return t($ => $.core.search.hint, {context: 'sportsEvent', name: instanceName});
    case 'book':
      return t($ => $.core.search.hint, {context: 'book', name: instanceName});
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
