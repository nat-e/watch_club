import {useQueryClient} from '@tanstack/react-query';
import {markPlaylistsSeen, reloadPlaylists} from '@watchclub/core/playlists/playlists';
import {Stack, useFocusEffect} from 'expo-router';
import {useCallback} from 'react';
import {useTranslation} from 'react-i18next';
import {TabStack} from '@/components/layouts/tab-stack';

// A link to a Playlist, such as from a Content's screen, opens the Playlists below it, for the back
// button
// biome-ignore lint/style/useNamingConvention: Expo Router reads this name
export const unstable_settings = {anchor: 'playlists'};

/**
 * The Playlists, the Playlists that open over them, and their sheets, under a header with their
 * name. They reload each time the tab comes into view, and leaving it saves that the User saw the
 * Playlists shared with them.
 */
export default function PlaylistsLayout() {
  const {t} = useTranslation('core');
  const queryClient = useQueryClient();

  // Native tabs stay loaded while the User is elsewhere, so the Playlists reload when the tab comes
  // into view. Leaving the tab, rather than the list, saves that the User saw them, so that the New
  // badges stay while they open the Playlists and come back
  useFocusEffect(
    useCallback(() => {
      void reloadPlaylists(queryClient);
      return () => {
        void markPlaylistsSeen(queryClient);
      };
    }, [queryClient]),
  );

  return (
    <TabStack>
      <Stack.Screen name="playlists" options={{title: t($ => $.core.playlists.title)}} />
      <Stack.Screen name="playlists/[id]" options={{title: ''}} />
      <Stack.Screen
        name="new-playlist"
        options={{title: t($ => $.core.playlists.newPlaylist), presentation: 'modal'}}
      />
      <Stack.Screen
        name="rename/[playlistId]"
        options={{title: t($ => $.core.playlists.renamePlaylist), presentation: 'modal'}}
      />
      <Stack.Screen name="share/[playlistId]" options={{title: '', presentation: 'modal'}} />
      <Stack.Screen name="add/[playlistId]" options={{title: '', presentation: 'modal'}} />
    </TabStack>
  );
}
