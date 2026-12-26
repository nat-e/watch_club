/**
 * Loading a list page by page, for every screen that shows one.
 */
import {
  hashKey,
  type QueryKey,
  type UseInfiniteQueryOptions,
  useInfiniteQuery,
} from '@tanstack/react-query';
import {useCallback, useEffect, useRef, useState} from 'react';

/** A list that loads page by page, as TanStack Query describes it. */
export interface PagedQuery<Data, Failure> {
  /** The pages loaded so far, as the query's `select` returns them */
  data?: Data;
  /** The error of the last load, null when it worked */
  error: Failure | null;
  isError: boolean;
  hasNextPage: boolean;
  isFetchingNextPage: boolean;
  /** Whether the next page failed to load, until `loadMore` or `refetch` loads again */
  isFetchNextPageError: boolean;
  /**
   * Loads the next page, unless there's none or one is loading. While the list reloads, the next
   * page loads after it. Doesn't try again after a failure. The same function until the query's key
   * changes
   */
  loadMore: () => void;
  /** Loads the pages again, or the first one after it failed */
  refetch: () => Promise<unknown>;
}

/** A call of `loadMore`. */
interface NextPageRequest {
  /** The hash of the key of the query whose next page is wanted */
  queryHash: string;
}

/** The progress of a `NextPageRequest`. */
type RequestProgress =
  /** Nothing was fetching since the request */
  | 'new'
  /** The list is reloading: the next page loads after it */
  | 'waiting'
  /** The next page is loading */
  | 'loading'
  /** The next page loaded, failed, or is no longer wanted */
  | 'over';

/**
 * Returns the infinite query's state, and the function that loads its next page. It replaces
 * TanStack Query's `fetchNextPage`, which does nothing while the list reloads, and whose page is
 * lost when a reload starts before it came.
 */
export function usePagedQuery<Page, Failure, Data, Key extends QueryKey, PageParam>(
  options: UseInfiniteQueryOptions<Page, Failure, Data, Key, PageParam>,
): PagedQuery<Data, Failure> {
  const {
    data,
    error,
    isError,
    isFetching,
    hasNextPage,
    isFetchingNextPage,
    isFetchNextPageError,
    fetchNextPage,
    refetch,
  } = useInfiniteQuery(options);

  // The key is a new array on each render, but its hash stays the same
  const queryHash = hashKey(options.queryKey);
  // A state, as the effect below must run after each call. Calling `fetchNextPage` right away could
  // load a page of the former query: `useInfiniteQuery` changes query in an effect, which runs
  // after those of the components inside the screen
  const [request, setRequest] = useState<NextPageRequest>();
  const loadMore = useCallback(() => {
    setRequest({queryHash});
  }, [queryHash]);

  const progress = useRef<RequestProgress>('over');
  // biome-ignore lint/correctness/useExhaustiveDependencies: each request starts anew
  useEffect(() => {
    progress.current = 'new';
  }, [request]);

  useEffect(() => {
    if (request === undefined || progress.current === 'over') {
      return;
    }
    if (request.queryHash !== queryHash || !hasNextPage) {
      progress.current = 'over';
      return;
    }
    if (isFetching) {
      // A reload that starts while the next page loads takes its place
      progress.current = isFetchingNextPage ? 'loading' : 'waiting';
      return;
    }

    const hasReloadFailed = progress.current === 'waiting' && isError;
    if (progress.current === 'loading' || hasReloadFailed) {
      progress.current = 'over';
      return;
    }
    progress.current = 'loading';
    void fetchNextPage({cancelRefetch: false});
  }, [request, queryHash, hasNextPage, isFetching, isFetchingNextPage, isError, fetchNextPage]);

  return {
    data,
    error,
    isError,
    hasNextPage,
    isFetchingNextPage,
    isFetchNextPageError,
    refetch,
    loadMore,
  };
}
