/**
 * Loading the next page of a list, for every screen whose list loads page by page.
 */
import {
  type FetchNextPageOptions,
  hashKey,
  type QueryClient,
  type QueryKey,
  useQueryClient,
} from '@tanstack/react-query';
import {useCallback} from 'react';

/** The `fetchNextPage` of an infinite query's result */
type FetchNextPage = (options: FetchNextPageOptions) => Promise<{hasNextPage: boolean}>;

/**
 * Returns the function that loads the next page of the infinite query with this key, as
 * `loadNextPage` does. It's the same function on every render, until the key changes.
 */
export function useLoadNextPage(queryKey: QueryKey, fetchNextPage: FetchNextPage): () => void {
  const queryClient = useQueryClient();
  // The key is a new array on each render, but its hash stays the same
  const queryHash = hashKey(queryKey);
  return useCallback(() => {
    void loadNextPage(queryClient, queryHash, fetchNextPage);
  }, [queryClient, queryHash, fetchNextPage]);
}

/**
 * Loads the next page of the infinite query with this hash, unless one is loading. When its pages
 * are reloading, the next one loads after them. Doesn't try again after a failure.
 */
export async function loadNextPage(
  queryClient: QueryClient,
  queryHash: string,
  fetchNextPage: FetchNextPage,
): Promise<void> {
  // While the pages reload, `fetchNextPage` only waits for the reload, and a reload that starts
  // later takes the next page's place: it's asked for again after either
  let isStillWanted: boolean;
  do {
    const {hasNextPage} = await fetchNextPage({cancelRefetch: false});

    const query = queryClient.getQueryCache().get(queryHash);
    const wasNextPage = query?.state.fetchMeta?.fetchMore?.direction === 'forward';
    // No screen shows the query any more once the User left, or changed the filters
    const isShown = query?.isActive() ?? false;
    isStillWanted = hasNextPage && isShown && !wasNextPage;
  } while (isStillWanted);
}
