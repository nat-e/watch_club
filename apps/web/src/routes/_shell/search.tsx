import {createFileRoute, Link, stripSearchParams} from '@tanstack/react-router';
import type {SearchScope} from '@watchclub/api';
import {DEFAULT_SEARCH_SCOPE, isSearchScope, useSearch} from '@watchclub/core/contents/search';
import {useTranslation} from 'react-i18next';
import {contentLink} from '@/components/contents/content-page';
import {SearchField} from '@/components/contents/search-field';
import {
  SearchResultSummary,
  SearchScopes,
  SearchStatus,
} from '@/components/contents/search-results';
import {Page} from '@/components/layouts/page';
import {LoadMore} from '@/components/load-more';

/**
 * Every result of a search in a scope, which loads more as the User scrolls. The search field opens
 * it, and stays in the bar to search again. The URL leaves out the default scope.
 */
export const Route = createFileRoute('/_shell/search')({
  validateSearch: (search: Record<string, unknown>): {query: string; scope: SearchScope} => ({
    query: typeof search.query === 'string' ? search.query.trim() : '',
    scope: isSearchScope(search.scope) ? search.scope : DEFAULT_SEARCH_SCOPE,
  }),
  search: {middlewares: [stripSearchParams({scope: DEFAULT_SEARCH_SCOPE})]},
  component: SearchPage,
});

function SearchPage() {
  const {t} = useTranslation('core');
  const {query, scope} = Route.useSearch();
  const navigate = Route.useNavigate();
  const search = useSearch(query, scope);

  return (
    <Page title={t($ => $.core.search.search)} actions={<SearchField />}>
      <div className="flex">
        <SearchScopes
          scope={scope}
          onScopeChange={newScope => {
            void navigate({search: {query, scope: newScope}, replace: true});
          }}
        />
      </div>
      <div>
        <SearchStatus
          status={search.status}
          scope={scope}
          query={query}
          count={search.results.length}
          retry={search.retry}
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
            key={`${scope}/${query}`}
            loadMore={search.loadMore}
            loadedPages={search.loadedPages}
          />
        )}
      </div>
    </Page>
  );
}
