import {DEFAULT_SEARCH_FILTERS, useSearch, useTypedQuery} from '@watchclub/core/contents/search';
import {router, Stack} from 'expo-router';
import {useState} from 'react';
import {useTranslation} from 'react-i18next';
import {SearchResults, useSearchBarFocusedOnOpen} from '@/components/contents/search-results';
import {useHiddenTabBar} from '@/tab-bar';

/**
 * Search, over the whole screen: the search bar in its header, which has the keyboard as it opens,
 * then the filters and the results. Closing the search bar closes search.
 */
export default function Search() {
  const {t} = useTranslation('core');
  const searchBar = useSearchBarFocusedOnOpen();
  const [text, setText] = useState('');
  const [filters, setFilters] = useState(DEFAULT_SEARCH_FILTERS);
  const query = useTypedQuery(text);
  const search = useSearch(query, filters);
  useHiddenTabBar();

  return (
    <>
      <Stack.SearchBar
        ref={searchBar}
        autoFocus
        placeholder={t($ => $.core.search.search)}
        onChangeText={event => {
          setText(event.nativeEvent.text);
        }}
        onCancelButtonPress={() => {
          router.back();
        }}
        onClose={() => {
          router.back();
        }}
        hideWhenScrolling={false}
      />
      <SearchResults
        search={search}
        query={query.trim()}
        filters={filters}
        onFiltersChange={setFilters}
      />
    </>
  );
}
