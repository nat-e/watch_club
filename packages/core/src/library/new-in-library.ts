/**
 * The latest Content to join the Library, in rows, as Home shows it in both apps.
 */
import {type QueryClient, queryOptions, useQuery} from '@tanstack/react-query';
import {
  type LibraryContent,
  listNewContents,
  listNewContentsQueryKey,
  type NewContents,
} from '@watchclub/api';
import type {TFunction} from 'i18next';
import {useTranslation} from 'react-i18next';
import {useInstanceName} from '../instance';

/** The query of the latest Content to join the Library, the last added first in each list. */
export const newInLibraryQuery = queryOptions({
  queryKey: listNewContentsQueryKey(),
  // The generated one would ask the Instance's address in the key, which the mobile app only sets
  // once this module loaded
  queryFn: async ({signal}) => {
    const {data} = await listNewContents({signal, throwOnError: true});
    return data;
  },
});

/**
 * Reloads what's new in the Library, as when Home comes back into view in the mobile app, whose
 * tabs stay loaded rather than opening again.
 */
export async function reloadNewInLibrary(queryClient: QueryClient): Promise<void> {
  await queryClient.invalidateQueries({queryKey: newInLibraryQuery.queryKey});
}

/** A row of what's new in the Library. */
export interface NewInLibraryRow {
  id: keyof NewContents;
  /** Its heading, such as "New sports events" */
  title: string;
  /** The last added first, never empty */
  contents: LibraryContent[];
}

/** The rows of what's new in the Library on Home, and how loading them goes. */
export interface NewInLibrary {
  /** The progress of loading it: it loads when Home opens */
  status: 'loading' | 'failed' | 'done';
  /** The rows that have Content. None once it's done means that the Library is empty */
  rows: NewInLibraryRow[];
  /** Loads it again, after it failed */
  retry: () => void;
}

/** Returns what's new in the Library. */
export function useNewInLibrary(): NewInLibrary {
  const {t} = useTranslation('core');
  const instanceName = useInstanceName();
  const newContents = useQuery(newInLibraryQuery);
  return {
    status: newContents.data ? 'done' : newContents.isError ? 'failed' : 'loading',
    rows: newContents.data ? newInLibraryRows(newContents.data, instanceName, t) : [],
    retry: () => {
      void newContents.refetch();
    },
  };
}

/** Returns the rows of what's new that have Content, in Home's order. */
export function newInLibraryRows(
  newContents: NewContents,
  instanceName: string,
  t: TFunction<'core'>,
): NewInLibraryRow[] {
  const rows: NewInLibraryRow[] = [
    {
      id: 'movies_and_tv_shows',
      title: t($ => $.core.home.newInLibrary, {name: instanceName}),
      contents: newContents.movies_and_tv_shows,
    },
    {
      id: 'sports_events',
      title: t($ => $.core.home.newSportsEvents),
      contents: newContents.sports_events,
    },
    {id: 'books', title: t($ => $.core.home.newBooks), contents: newContents.books},
  ];
  return rows.filter(row => row.contents.length > 0);
}
