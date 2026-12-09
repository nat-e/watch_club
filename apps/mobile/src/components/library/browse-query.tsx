import {type BrowseQuery, DEFAULT_BROWSE_QUERY} from '@watchclub/core/library/browse';
import {createContext, type ReactNode, use, useState} from 'react';

/** The query Browse shows, and the function that changes it. */
interface BrowseQueryState {
  query: BrowseQuery;
  setQuery: (query: BrowseQuery) => void;
}

const BrowseQueryContext = createContext<BrowseQueryState | null>(null);

/**
 * Holds what Browse shows for the screens of its tab: Browse, and its filters' screen, which
 * changes it. Browse opens as `DEFAULT_BROWSE_QUERY` each time the app starts.
 */
export function BrowseQueryProvider({children}: {children: ReactNode}) {
  const [query, setQuery] = useState(DEFAULT_BROWSE_QUERY);
  return <BrowseQueryContext value={{query, setQuery}}>{children}</BrowseQueryContext>;
}

/** Returns the query Browse shows, and the function that changes it. */
export function useBrowseQuery(): BrowseQueryState {
  const state = use(BrowseQueryContext);
  if (state === null) {
    throw new Error('useBrowseQuery needs a BrowseQueryProvider above it');
  }
  return state;
}
