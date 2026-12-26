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
    isPaused,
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

  const lastRequest = useRef<NextPageRequest>(undefined);
  const progress = useRef<RequestProgress>('over');

  useEffect(() => {
    if (request === undefined) {
      return;
    }
    if (lastRequest.current !== request) {
      lastRequest.current = request;
      progress.current = 'new';
    }

    if (progress.current === 'over') {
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
    // Offline, or in the background, a load waits to try again: it isn't over
    if (isPaused) {
      return;
    }

    const hasReloadFailed = progress.current === 'waiting' && isError;
    if (progress.current === 'loading' || hasReloadFailed) {
      progress.current = 'over';
      return;
    }
    progress.current = 'loading';
    void fetchNextPage({cancelRefetch: false}).then(() => {
      // A page can come before React shows that it was loading, and this effect then doesn't run
      if (lastRequest.current === request && progress.current === 'loading') {
        progress.current = 'over';
      }
    });
  }, [
    request,
    queryHash,
    hasNextPage,
    isFetching,
    isPaused,
    isFetchingNextPage,
    isError,
    fetchNextPage,
  ]);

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
