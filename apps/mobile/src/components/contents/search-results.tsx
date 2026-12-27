import {Button} from '@expo/ui';
import type {SearchResult} from '@watchclub/api';
import {useContentTypeNames} from '@watchclub/core/contents/content';
import {
  SEARCH_SCOPES,
  type Search,
  type SearchFilters,
  searchResultDetails,
  useSearchHint,
  useSearchScopeNames,
} from '@watchclub/core/contents/search';
import {useInstanceName} from '@watchclub/core/instance';
import {type NativeStackNavigationProp, useNavigation} from 'expo-router';
import {type ReactElement, type ReactNode, type RefObject, useEffect, useRef} from 'react';
import {useTranslation} from 'react-i18next';
import {
  type AccessibilityRole,
  type AccessibilityState,
  ActivityIndicator,
  FlatList,
  Pressable,
  Text,
  View,
} from 'react-native';
import type {SearchBarCommands} from 'react-native-screens';
import {Chip} from '@/components/chip';
import {ChoiceChips} from '@/components/choice-chips';
import {openContentScreen} from '@/components/contents/content-screen';
import {Poster} from '@/components/contents/poster';
import {Message} from '@/components/message';
import {useAnnouncement} from '@/components/text';

/**
 * Returns the ref of a screen's search bar, which gets the keyboard once the screen shows. Only the
 * first time, so the keyboard stays closed when the User comes back from a result.
 */
export function useSearchBarFocusedOnOpen(): RefObject<SearchBarCommands | null> {
  const navigation = useNavigation<NativeStackNavigationProp<Record<string, undefined>>>();
  const searchBar = useRef<SearchBarCommands>(null);

  // iOS has no `autoFocus`, and can only focus the search bar once the screen shows
  useEffect(() => {
    const unsubscribe = navigation.addListener('transitionEnd', () => {
      searchBar.current?.focus();
      unsubscribe();
    });
    return unsubscribe;
  }, [navigation]);

  return searchBar;
}

/**
 * The filters of a search, then its results, which load more as the User scrolls, or what
 * shows in their place: a hint before typing, a spinner, an error or no results. Each result opens
 * its Content's screen, unless `renderResult` draws it otherwise, such as to add it to a Playlist.
 */
export function SearchResults({
  search,
  query,
  filters,
  onFiltersChange,
  hint,
  renderResult = result => <SearchResultLink result={result} />,
}: {
  search: Search;
  query: string;
  filters: SearchFilters;
  onFiltersChange: (filters: SearchFilters) => void;
  /** The hint before the User types, in place of the filters', which says what the search is for */
  hint?: string;
  /** Draws a result, such as a `SearchResultRow` that acts on it */
  renderResult?: (result: SearchResult) => ReactElement;
}) {
  return (
    <FlatList
      data={search.results}
      keyExtractor={result => `${result.content_type}/${result.external_id}`}
      renderItem={({item}) => renderResult(item)}
      onEndReached={search.loadMore}
      // A screen ahead, so the next page is there before the User reaches the end
      onEndReachedThreshold={1}
      ListHeaderComponent={
        <SearchFilterChips filters={filters} onFiltersChange={onFiltersChange} />
      }
      ListEmptyComponent={
        <SearchStatus search={search} filters={filters} query={query} hint={hint} />
      }
      // Doesn't grow to the screen's height, which would center the messages under iOS's keyboard
      contentContainerClassName="py-2"
      // Under the translucent header of iOS
      contentInsetAdjustmentBehavior="automatic"
      keyboardDismissMode="on-drag"
      keyboardShouldPersistTaps="handled"
    />
  );
}

/**
 * The chips that filter a search: the scopes it can look in, one per Metadata Provider, as their
 * results can't share one list, then the one that keeps only the Library's Content. That one has its
 * own row, as a phone's screen has no room for it after the scopes, where Users would have to scroll
 * to find it.
 */
function SearchFilterChips({
  filters,
  onFiltersChange,
}: {
  filters: SearchFilters;
  onFiltersChange: (filters: SearchFilters) => void;
}) {
  const {t} = useTranslation('core');
  const scopeNames = useSearchScopeNames();
  const instanceName = useInstanceName();
  return (
    <View>
      <ChoiceChips
        label={t($ => $.core.search.scope)}
        options={SEARCH_SCOPES.map(option => ({value: option, label: scopeNames[option]}))}
        value={filters.scope}
        onChange={scope => {
          onFiltersChange({...filters, scope});
        }}
      />
      <View className="flex-row px-4 pb-2">
        <Chip
          role="checkbox"
          label={t($ => $.core.search.inLibrary, {name: instanceName})}
          isOn={filters.inLibrary}
          onPress={() => {
            onFiltersChange({...filters, inLibrary: !filters.inLibrary});
          }}
        />
      </View>
    </View>
  );
}

/** A search result that opens its Content's screen. */
function SearchResultLink({result}: {result: SearchResult}) {
  return (
    <SearchResultRow
      result={result}
      onPress={() => {
        openContentScreen(result);
      }}
    />
  );
}

/**
 * A search result's poster, title, type and details, such as its year, with what `children` adds on
 * its right, such as a checkmark. Pressing it does what `onPress` does.
 */
export function SearchResultRow({
  result,
  onPress,
  disabled = false,
  accessibilityRole = 'button',
  accessibilityState,
  children,
}: {
  result: SearchResult;
  onPress: () => void;
  /** Whether it can't be pressed for now, such as while a change it made saves */
  disabled?: boolean;
  /** Its role for screen readers, such as `checkbox` for a result that toggles */
  accessibilityRole?: AccessibilityRole;
  accessibilityState?: AccessibilityState;
  children?: ReactNode;
}) {
  const {i18n} = useTranslation();
  const contentTypeNames = useContentTypeNames();
  const details = [
    contentTypeNames[result.content_type],
    ...searchResultDetails(result, i18n.language),
  ].join(' · ');
  return (
    <Pressable
      accessibilityRole={accessibilityRole}
      accessibilityState={accessibilityState}
      onPress={onPress}
      disabled={disabled}
      className="flex-row items-center gap-4 px-4 py-2 active:bg-pressed focus:bg-accent"
    >
      <Poster image={result.poster} width={56} />
      <View className="flex-1 gap-1">
        <Text className="text-base font-semibold text-foreground" numberOfLines={2}>
          {result.title}
        </Text>
        <Text className="text-sm text-muted-foreground">{details}</Text>
      </View>
      {children}
    </Pressable>
  );
}

/**
 * The hint, spinner, error or no results that a search shows in place of its results, right under
 * the filters. The hint is the filters', unless `hint` replaces it.
 */
function SearchStatus({
  search,
  filters,
  query,
  hint,
}: {
  search: Search;
  filters: SearchFilters;
  query: string;
  hint?: string;
}) {
  const {t} = useTranslation('core');
  const filtersHint = useSearchHint(filters);
  const failed = t($ => $.core.search.failed);
  useAnnouncement(search.status === 'failed' ? failed : undefined);

  switch (search.status) {
    case 'idle':
      return <Message text={hint ?? filtersHint} />;
    case 'loading':
      return (
        <View className="items-center p-6">
          <ActivityIndicator accessibilityLabel={t($ => $.core.search.searching)} />
        </View>
      );
    case 'failed':
      return (
        <Message text={failed}>
          <Button
            variant="outlined"
            label={t($ => $.core.controls.tryAgain)}
            onPress={search.retry}
          />
        </Message>
      );
    case 'done':
      return <Message text={t($ => $.core.search.nothingFound, {query})} />;
  }
}
