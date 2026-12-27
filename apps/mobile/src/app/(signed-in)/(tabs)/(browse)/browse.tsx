import filterAltIcon from '@expo/material-symbols/filter_alt.xml';
import filterListIcon from '@expo/material-symbols/filter_list.xml';
import searchIcon from '@expo/material-symbols/search.xml';
import {countMoreFilters, useLibrary} from '@watchclub/core/library/browse';
import {router, Stack} from 'expo-router';
import type {ComponentProps} from 'react';
import {useTranslation} from 'react-i18next';
import {Platform} from 'react-native';
import {TabToolbar} from '@/components/layouts/tab-toolbar';
import {useBrowseQuery} from '@/components/library/browse-query';
import {LibraryPosters} from '@/components/library/library-posters';

/**
 * Browse, where Users look through the Library, one Content Type at a time, with the buttons that
 * open its filters and search in its header.
 */
export default function Browse() {
  const {t} = useTranslation('core');
  const {query, setQuery} = useBrowseQuery();
  const library = useLibrary(query);
  const filterCount = countMoreFilters(query);
  const isFiltered = filterCount > 0;

  return (
    <>
      <TabToolbar>
        <Stack.Toolbar.Button
          icon={filtersIcon(isFiltered)}
          accessibilityLabel={
            isFiltered
              ? t($ => $.core.browse.moreFiltersOn, {count: filterCount})
              : t($ => $.core.browse.moreFilters)
          }
          onPress={() => {
            router.push('/browse-filters');
          }}
        />
        <Stack.Toolbar.Button
          // Android can't draw SF Symbols
          icon={Platform.OS === 'android' ? searchIcon : 'magnifyingglass'}
          accessibilityLabel={t($ => $.core.search.search)}
          onPress={() => {
            router.push('/search');
          }}
        />
      </TabToolbar>
      <LibraryPosters library={library} query={query} onQueryChange={setQuery} />
    </>
  );
}

/** Returns the icon of the button that opens the sort and filters, filled while a filter is on. */
function filtersIcon(isFiltered: boolean): ComponentProps<typeof Stack.Toolbar.Button>['icon'] {
  if (Platform.OS === 'android') {
    return isFiltered ? filterAltIcon : filterListIcon;
  }
  // Without a circle while no filter is on, as iOS 26 draws the button in its own
  return isFiltered ? 'line.3.horizontal.decrease.circle.fill' : 'line.3.horizontal.decrease';
}
