import {
  createFileRoute,
  Link,
  type SearchSchemaInput,
  stripSearchParams,
} from '@tanstack/react-router';
import {
  DEFAULT_SEARCH_FILTERS,
  parseSearchFilters,
  type SearchFilters,
  useSearch,
  useSearchHint,
} from '@watchclub/core/contents/search';
import {useTranslation} from 'react-i18next';
import {contentLink} from '@/components/contents/content-page';
import {SearchField} from '@/components/contents/search-field';
import {
  SearchFilterChips,
  SearchResultSummary,
  SearchStatus,
} from '@/components/contents/search-results';
import {Page} from '@/components/layouts/page';
import {LoadMore} from '@/components/load-more';

/** The search page's URL: the query and its filters. */
interface SearchPageSearch extends SearchFilters {
  query: string;
}

/**
 * Every result of a search with its filters, which loads more as the User scrolls. The search field
 * opens it, and stays in the bar to search again. The URL leaves out the default filters.
 */
export const Route = createFileRoute('/_shell/search')({
  // Links may leave out any of it
  validateSearch: (search: Partial<SearchPageSearch> & SearchSchemaInput): SearchPageSearch => ({
    query: typeof search.query === 'string' ? search.query.trim() : '',
    ...parseSearchFilters(search),
  }),
  search: {middlewares: [stripSearchParams(DEFAULT_SEARCH_FILTERS)]},
  component: SearchPage,
});

function SearchPage() {
  const {t} = useTranslation('core');
  const {query, ...filters} = Route.useSearch();
  const navigate = Route.useNavigate();
  const search = useSearch(query, filters);
  const hint = useSearchHint(filters);

  return (
    <Page
      title={t($ => $.core.search.search)}
      actions={<SearchField query={query} filters={filters} />}
      toolbar={
        <SearchFilterChips
          filters={filters}
          onFiltersChange={newFilters => {
            void navigate({search: {query, ...newFilters}, replace: true});
          }}
        />
      }
    >
      <div>
        <SearchStatus
          status={search.status}
          query={query}
          count={search.results.length}
          retry={search.retry}
          hint={hint}
        />
        <ul className="flex flex-col gap-1">
          {search.results.map(result => (
            <li key={`${result.content_type}/${result.external_id}`}>
              <Link
                {...contentLink(result)}
                className="flex items-center gap-4 rounded-md p-2 transition-colors hover:bg-accent focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring"
              >
                <SearchResultSummary result={result} overview />
              </Link>
            </li>
          ))}
        </ul>
        {/* Anew for each search, whose first pages load as the previous one's did */}
        {search.hasMore && (
          <LoadMore
            key={`${filters.contentType}/${filters.inLibrary}/${query}`}
            loadMore={search.loadMore}
            loadedPages={search.loadedPages}
          />
        )}
      </div>
    </Page>
  );
}
