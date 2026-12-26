import {createFileRoute, type SearchSchemaInput, stripSearchParams} from '@tanstack/react-router';
import {
  type BrowseQuery,
  clearFilters,
  DEFAULT_BROWSE_QUERY,
  filterChoicesQuery,
  isFiltered,
  libraryQuery,
  parseBrowseQuery,
  useLibrary,
} from '@watchclub/core/library/browse';
import {useEffect, useRef} from 'react';
import {useTranslation} from 'react-i18next';
import {SearchField} from '@/components/contents/search-field';
import {Page} from '@/components/layouts/page';
import {BrowseBar} from '@/components/library/browse-bar';
import {LibraryPosters} from '@/components/library/library-posters';

/** Browse's URL: what it shows, and the number of pages loaded, which Back and reload load again. */
interface BrowseSearch extends BrowseQuery {
  pages: number;
}

/**
 * Browse, where Users look through the Library, and search for any Content. Its URL holds what it
 * shows, without the defaults, so Back undoes a filter. It also counts the pages loaded, which its
 * loader loads before it shows, so that Back and reload land on the same poster.
 */
export const Route = createFileRoute('/_shell/browse')({
  // Links may leave out any of it
  validateSearch: (search: Partial<BrowseSearch> & SearchSchemaInput): BrowseSearch => ({
    ...parseBrowseQuery(search),
    pages: pagesLoaded(search.pages),
  }),
  search: {middlewares: [stripSearchParams({...DEFAULT_BROWSE_QUERY, pages: 1})]},
  loaderDeps: ({search}) => search,
  // The pages in the cache as they are, which Browse then reloads, or all of them. The choices of
  // its filters too, which tell whether it offers More, though Browse shows without them
  loader: ({context, deps}) => {
    const {pages, ...query} = deps;
    return Promise.all([
      context.queryClient.infiniteQuery({...libraryQuery(query), pages, staleTime: 'static'}),
      context.queryClient.prefetchQuery(filterChoicesQuery(query.contentType)),
    ]);
  },
  component: Browse,
});

/** Returns the number of pages a URL asks for, from its text: 1 unless it's a whole number above. */
function pagesLoaded(value: unknown): number {
  const pages = Number(value);
  return Number.isInteger(pages) && pages > 1 ? pages : 1;
}

function Browse() {
  const {t} = useTranslation('core');
  const {pages, ...query} = Route.useSearch();
  const navigate = Route.useNavigate();
  const library = useLibrary(query);
  const focusAfterClearing = useRef<HTMLButtonElement>(null);

  // Counts each page loaded in the URL, without a step in the history or a scroll to the top
  useEffect(() => {
    if (library.loadedPages > pages) {
      void navigate({
        search: previous => ({...previous, pages: library.loadedPages}),
        replace: true,
        resetScroll: false,
      });
    }
  }, [library.loadedPages, pages, navigate]);

  // From the first page, as another query has other pages
  const showQuery = (newQuery: BrowseQuery) => {
    return navigate({search: {...newQuery, pages: 1}});
  };
  // The focus moves once the filters are off, so that screen readers don't hear Not watched as on
  const showWithoutFilters = async () => {
    await showQuery(clearFilters(query));
    focusAfterClearing.current?.focus();
  };

  return (
    <Page
      title={t($ => $.core.browse.title)}
      actions={<SearchField />}
      toolbar={
        <BrowseBar
          query={query}
          onQueryChange={showQuery}
          onClearFilters={showWithoutFilters}
          focusAfterClearing={focusAfterClearing}
        />
      }
      width="full"
    >
      <LibraryPosters
        library={library}
        contentType={query.contentType}
        isFiltered={isFiltered(query)}
        onClearFilters={showWithoutFilters}
      />
    </Page>
  );
}
