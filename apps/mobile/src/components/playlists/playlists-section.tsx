import type {Content} from '@watchclub/api';
import {useContentPlaylists} from '@watchclub/core/playlists/playlists';
import {useAddToPlaylistHint} from '@watchclub/core/playlists/words';
import {router} from 'expo-router';
import {SymbolView} from 'expo-symbols';
import {useTranslation} from 'react-i18next';
import {Pressable, Text, View} from 'react-native';
import {useCSSVariable} from 'uniwind';
import {PlaylistRow} from '@/components/playlists/playlist-row';

/**
 * The User's Playlists that hold the Content, on its screen, each of which opens in the Playlists
 * tab, then the card that opens Add to playlist, which says what Playlists are for while none holds
 * it.
 */
export function PlaylistsSection({content}: {content: Content}) {
  const {t} = useTranslation('core');
  const highlight = String(useCSSVariable('--color-highlight'));
  const {isLoading, holding} = useContentPlaylists(content.id);
  const addToPlaylistHint = useAddToPlaylistHint(content.content_type);

  return (
    <View className="gap-3 pt-4">
      <Text accessibilityRole="header" className="px-4 font-heading text-xl text-foreground">
        {t($ => $.core.playlists.inPlaylists)}
      </Text>
      {holding.length > 0 && (
        <View>
          {holding.map(playlist => (
            <PlaylistRow key={playlist.id} playlist={playlist} />
          ))}
        </View>
      )}
      <Pressable
        accessibilityRole="button"
        onPress={() => {
          router.push({
            pathname: '/add-to-playlist/[contentId]',
            params: {
              contentId: content.id,
              contentType: content.content_type,
              externalId: content.external_id,
              title: content.title,
            },
          });
        }}
        className="mx-4 flex-row items-center gap-4 rounded-xl border border-highlight-border bg-highlight-subtle p-4 shadow-sm active:bg-pressed focus:border-ring"
      >
        <View
          className="size-12 items-center justify-center rounded-full border border-highlight-border"
          accessibilityElementsHidden
          importantForAccessibility="no-hide-descendants"
        >
          <SymbolView
            name={{ios: 'text.badge.plus', android: 'playlist_add'}}
            tintColor={highlight}
            size={20}
          />
        </View>
        <View className="flex-1 gap-1">
          <Text className="text-base font-semibold text-highlight">
            {t($ => $.core.playlists.addToPlaylist)}
          </Text>
          {!isLoading && holding.length === 0 && (
            <Text className="text-sm text-muted-foreground">{addToPlaylistHint}</Text>
          )}
        </View>
      </Pressable>
    </View>
  );
}
