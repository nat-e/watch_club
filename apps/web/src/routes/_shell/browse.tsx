import {createFileRoute, type SearchSchemaInput, stripSearchParams} from '@tanstack/react-router';
import {DEFAULT_SEARCH_FILTERS} from '@watchclub/core/contents/search';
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
import {useRef} from 'react';
import {useTranslation} from 'react-i18next';
import {SearchField} from '@/components/contents/search-field';
import {Page} from '@/components/layouts/page';
import {BrowseBar} from '@/components/library/browse-bar';
import {LibraryPosters} from '@/components/library/library-posters';

/**
 * Browse, where Users look through the Library, and search for any Content. Its URL holds what it
 * shows, without the defaults, so Back undoes a filter. Back also lands on the same poster, as the
 * cache keeps every page loaded, while a reload starts from the first page.
 */
export const Route = createFileRoute('/_shell/browse')({
  // Links may leave out any of it
  validateSearch: (search: Partial<BrowseQuery> & SearchSchemaInput): BrowseQuery =>
    parseBrowseQuery(search),
  search: {middlewares: [stripSearchParams(DEFAULT_BROWSE_QUERY)]},
  loaderDeps: ({search}) => search,
  // The pages in the cache as they are, which Browse then reloads, or the first one. The choices of
  // its filters too, which tell whether it offers More, though Browse shows without them
  loader: ({context, deps: query}) =>
    Promise.all([
      context.queryClient.infiniteQuery({...libraryQuery(query), staleTime: 'static'}),
      context.queryClient.prefetchQuery(filterChoicesQuery(query.contentType)),
    ]),
  component: Browse,
});

function Browse() {
  const {t} = useTranslation('core');
  const query = Route.useSearch();
  const navigate = Route.useNavigate();
  const library = useLibrary(query);
  const focusAfterClearing = useRef<HTMLButtonElement>(null);

  const showQuery = (newQuery: BrowseQuery) => navigate({search: newQuery});
  // The focus moves once the filters are off, so that screen readers don't hear Not watched as on
  const showWithoutFilters = async () => {
    await showQuery(clearFilters(query));
    focusAfterClearing.current?.focus();
  };

  return (
    <Page
      title={t($ => $.core.browse.title)}
      actions={
        <SearchField
          query=""
          filters={{...DEFAULT_SEARCH_FILTERS, contentType: query.contentType}}
        />
      }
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
