import {countMoreFilters, useLibrary} from '@watchclub/core/library/browse';
import {router, Stack} from 'expo-router';
import {type AndroidSymbol, type SFSymbol, SymbolView} from 'expo-symbols';
import {useTranslation} from 'react-i18next';
import {Pressable, View} from 'react-native';
import {useCSSVariable} from 'uniwind';
import {useBrowseQuery} from '@/components/library/browse-query';
import {LibraryPosters} from '@/components/library/library-posters';

/**
 * Browse, where Users look through the Library, one Content Type at a time, with the buttons that
 * open its filters and search in its header.
 */
export default function Browse() {
  const {query, setQuery} = useBrowseQuery();
  const library = useLibrary(query);
  const filterCount = countMoreFilters(query);

  return (
    <>
      <Stack.Screen
        options={{
          headerRight: () => (
            <View className="flex-row items-center gap-5">
              <FiltersButton filterCount={filterCount} />
              <SearchButton />
            </View>
          ),
        }}
      />
      <LibraryPosters library={library} query={query} onQueryChange={setQuery} />
    </>
  );
}

/** The button that opens Browse's sort and filters, filled while a filter is on. */
function FiltersButton({filterCount}: {filterCount: number}) {
  const {t} = useTranslation('core');
  const isFiltered = filterCount > 0;
  return (
    <HeaderButton
      label={
        isFiltered
          ? t($ => $.core.browse.moreFiltersOn, {count: filterCount})
          : t($ => $.core.browse.moreFilters)
      }
      icon={
        isFiltered
          ? {ios: 'line.3.horizontal.decrease.circle.fill', android: 'filter_alt'}
          : {ios: 'line.3.horizontal.decrease.circle', android: 'filter_list'}
      }
      onPress={() => {
        router.push('/browse-filters');
      }}
    />
  );
}

/** The magnifying glass that opens search. */
function SearchButton() {
  const {t} = useTranslation('core');
  return (
    <HeaderButton
      label={t($ => $.core.search.search)}
      icon={{ios: 'magnifyingglass', android: 'search'}}
      onPress={() => {
        router.push('/search');
      }}
    />
  );
}

/** A button of Browse's header, as an icon. */
function HeaderButton({
  label,
  icon,
  onPress,
}: {
  /** Its action, which screen readers announce */
  label: string;
  icon: {ios: SFSymbol; android: AndroidSymbol};
  onPress: () => void;
}) {
  const foreground = useCSSVariable('--color-foreground');
  return (
    <Pressable accessibilityRole="button" accessibilityLabel={label} hitSlop={12} onPress={onPress}>
      <SymbolView name={icon} tintColor={String(foreground)} size={24} />
    </Pressable>
  );
}
