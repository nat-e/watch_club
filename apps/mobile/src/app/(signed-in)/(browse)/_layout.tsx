import {useQueryClient} from '@tanstack/react-query';
import {reloadLibrary} from '@watchclub/core/library/browse';
import {Stack, useFocusEffect} from 'expo-router';
import {useCallback} from 'react';
import {useTranslation} from 'react-i18next';
import {BrowseQueryProvider} from '@/components/library/browse-query';

/**
 * Browse's screens, under a header with their name: Browse, its sort and filters, which open over
 * it and share what it shows, search, which fades in over the whole screen, the Content screens it
 * opens, and a TV Show's Episodes, Recommend and Add to playlist, which open over a Content's
 * screen. The Library reloads each time the tab comes into view.
 */
export default function BrowseLayout() {
  const {t} = useTranslation('core');
  const queryClient = useQueryClient();

  // Native tabs stay loaded while the User is elsewhere, where they can finish a Content that Not
  // watched then hides
  useFocusEffect(
    useCallback(() => {
      void reloadLibrary(queryClient);
    }, [queryClient]),
  );

  return (
    <BrowseQueryProvider>
      <Stack>
        <Stack.Screen name="browse" options={{title: t($ => $.core.browse.title)}} />
        <Stack.Screen
          name="browse-filters"
          options={{title: t($ => $.core.browse.sortAndFilter), presentation: 'modal'}}
        />
        <Stack.Screen
          name="search"
          options={{title: t($ => $.core.search.search), animation: 'fade'}}
        />
        <Stack.Screen name="movies/[id]" options={{title: ''}} />
        <Stack.Screen name="shows/[id]" options={{title: ''}} />
        <Stack.Screen name="sports/[id]" options={{title: ''}} />
        <Stack.Screen name="books/[id]" options={{title: ''}} />
        <Stack.Screen name="episodes/[contentId]" options={{title: '', presentation: 'modal'}} />
        <Stack.Screen name="recommend/[contentId]" options={{title: '', presentation: 'modal'}} />
        <Stack.Screen
          name="add-to-playlist/[contentId]"
          options={{title: '', presentation: 'modal'}}
        />
      </Stack>
    </BrowseQueryProvider>
  );
}
