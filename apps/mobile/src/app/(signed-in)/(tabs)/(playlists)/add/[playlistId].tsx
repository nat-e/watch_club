import type {SearchResult} from '@watchclub/api';
import {DEFAULT_SEARCH_FILTERS, useSearch, useTypedQuery} from '@watchclub/core/contents/search';
import {
  type HoldToggle,
  usePlaylist,
  useSearchResultToggles,
} from '@watchclub/core/playlists/playlists';
import {usePlaylistName} from '@watchclub/core/playlists/words';
import {Stack, useLocalSearchParams} from 'expo-router';
import {SymbolView} from 'expo-symbols';
import {useState} from 'react';
import {useTranslation} from 'react-i18next';
import {View} from 'react-native';
import {toast} from 'sonner-native';
import {useCSSVariable} from 'uniwind';
import {
  SearchResultRow,
  SearchResults,
  useSearchBarFocusedOnOpen,
} from '@/components/contents/search-results';
import {SheetToolbar} from '@/components/layouts/sheet-screen';

/**
 * Add to a Playlist, which a Playlist opens over itself, under its name: the User searches as on
 * search, and each result adds it to the Playlist, or takes it out once it's there. A toast says
 * when a change failed.
 */
export default function AddToPlaylist() {
  const {t} = useTranslation('core');
  const {playlistId} = useLocalSearchParams<{playlistId: string}>();
  const {playlist} = usePlaylist(playlistId);
  const playlistName = usePlaylistName();
  const searchBar = useSearchBarFocusedOnOpen();
  const [text, setText] = useState('');
  const [filters, setFilters] = useState(DEFAULT_SEARCH_FILTERS);
  const query = useTypedQuery(text);
  const search = useSearch(query, filters);
  const toggles = useSearchResultToggles(playlistId, search.results, message => {
    toast.error(message);
  });
  const name = playlist ? playlistName(playlist) : '';

  return (
    <>
      <Stack.Screen options={{title: t($ => $.core.playlists.addTo, {playlist: name})}} />
      <SheetToolbar />
      <Stack.SearchBar
        ref={searchBar}
        autoFocus
        placeholder={t($ => $.core.search.search)}
        onChangeText={event => {
          setText(event.nativeEvent.text);
        }}
        hideWhenScrolling={false}
        // The sheet keeps its title and Done while the User searches
        hideNavigationBar={false}
      />
      <SearchResults
        search={search}
        query={query.trim()}
        filters={filters}
        onFiltersChange={setFilters}
        hint={t($ => $.core.playlists.searchHint)}
        renderResult={result => (
          <ResultToggle
            result={result}
            toggle={toggles.toggleOf(result)}
            onToggle={() => {
              toggles.toggle(result);
            }}
          />
        )}
      />
    </>
  );
}

/**
 * A search result that adds it to the Playlist, with a plus, or takes it out once the Playlist holds
 * it, with a checkmark. The checkmark changes at once, and the result can't be pressed while a
 * change saves.
 */
function ResultToggle({
  result,
  toggle,
  onToggle,
}: {
  result: SearchResult;
  /** Whether the Playlist holds the result, and whether that can change now */
  toggle: HoldToggle;
  onToggle: () => void;
}) {
  const [success, mutedForeground] = useCSSVariable([
    '--color-success',
    '--color-muted-foreground',
  ]).map(value => String(value));

  return (
    <SearchResultRow
      result={result}
      onPress={onToggle}
      disabled={toggle.isDisabled}
      accessibilityRole="checkbox"
      accessibilityState={{checked: toggle.isOn}}
    >
      {/* Screen readers read whether it's checked instead */}
      <View accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
        <SymbolView
          name={
            toggle.isOn
              ? {ios: 'checkmark.circle.fill', android: 'check_circle'}
              : {ios: 'plus.circle', android: 'add_circle'}
          }
          tintColor={toggle.isOn ? success : mutedForeground}
          size={24}
        />
      </View>
    </SearchResultRow>
  );
}
