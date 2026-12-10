import {useMutation} from '@tanstack/react-query';
import type {SearchResult} from '@watchclub/api';
import {DEFAULT_SEARCH_SCOPE, useSearch, useTypedQuery} from '@watchclub/core/contents/search';
import {
  addToPlaylistMutation,
  heldKey,
  removeFromPlaylistMutation,
  useHeldContents,
  usePlaylist,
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
 * search, and each result adds it to the Playlist, or takes it out once it's there.
 */
export default function AddToPlaylist() {
  const {t} = useTranslation('core');
  const {playlistId} = useLocalSearchParams<{playlistId: string}>();
  const {playlist} = usePlaylist(playlistId);
  const playlistName = usePlaylistName();
  const searchBar = useSearchBarFocusedOnOpen();
  const [text, setText] = useState('');
  const [scope, setScope] = useState(DEFAULT_SEARCH_SCOPE);
  const query = useTypedQuery(text);
  const search = useSearch(query, scope);
  const held = useHeldContents(playlistId, search.results);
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
        scope={scope}
        onScopeChange={setScope}
        hint={t($ => $.core.playlists.searchHint)}
        renderResult={result => (
          <ResultToggle
            result={result}
            playlistId={playlistId}
            heldContentId={held.get(heldKey(result))}
          />
        )}
      />
    </>
  );
}

/**
 * A search result that adds it to the Playlist, with a plus, or takes it out once the Playlist holds
 * it, with a checkmark. The checkmark changes at once, and a toast says when adding failed.
 */
function ResultToggle({
  result,
  playlistId,
  heldContentId,
}: {
  result: SearchResult;
  playlistId: string;
  /** The ID in WatchClub of the result, when the Playlist holds it, which removing it takes */
  heldContentId?: string;
}) {
  const {t} = useTranslation('core');
  const [success, mutedForeground] = useCSSVariable([
    '--color-success',
    '--color-muted-foreground',
  ]).map(value => String(value));
  const add = useMutation(addToPlaylistMutation);
  const remove = useMutation(removeFromPlaylistMutation);
  const isPending = add.isPending || remove.isPending;
  let isHeld = heldContentId !== undefined;
  if (add.isPending) {
    isHeld = true;
  } else if (remove.isPending) {
    isHeld = false;
  }

  const toggle = () => {
    if (isPending) {
      return;
    }
    if (heldContentId !== undefined) {
      remove.mutate(
        {playlistId, contentId: heldContentId},
        {
          onError: () => {
            toast.error(t($ => $.core.errors.somethingWentWrong));
          },
        },
      );
      return;
    }
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    const content = {content_type: result.content_type, external_id: result.external_id};
    add.mutate(
      {playlistId, content},
      {
        onError: () => {
          toast.error(t($ => $.core.playlists.addFailed, {title: result.title}));
        },
      },
    );
  };

  return (
    <SearchResultRow
      result={result}
      onPress={toggle}
      accessibilityRole="checkbox"
      accessibilityState={{checked: isHeld, busy: isPending}}
    >
      {/* Screen readers read whether it's checked instead */}
      <View accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
        <SymbolView
          name={
            isHeld
              ? {ios: 'checkmark.circle.fill', android: 'check_circle'}
              : {ios: 'plus.circle', android: 'add_circle'}
          }
          tintColor={isHeld ? success : mutedForeground}
          size={24}
        />
      </View>
    </SearchResultRow>
  );
}
