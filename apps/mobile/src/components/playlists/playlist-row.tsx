import type {Playlist, UserSummary} from '@watchclub/api';
import {useCurrentUser} from '@watchclub/core/accounts/current-user';
import {othersWithPlaylist} from '@watchclub/core/playlists/playlists';
import {useContentCounts, usePlaylistName, useSharingLine} from '@watchclub/core/playlists/words';
import {router} from 'expo-router';
import {SymbolView} from 'expo-symbols';
import {useTranslation} from 'react-i18next';
import {Pressable, Text, View} from 'react-native';
import {useCSSVariable} from 'uniwind';
import {SizedImage} from '@/components/contents/sized-image';
import {UserAvatars} from '@/components/conversations/people';
import {NewBadge} from '@/components/new-badge';

/** The side of a Playlist's tile in a list, in points */
const TILE_SIZE = 44;

/** Opens the Playlist's screen, in the Playlists tab, which holds the Playlists. */
export function openPlaylistScreen(playlistId: string): void {
  router.push({pathname: '/playlists/[id]', params: {id: playlistId}});
}

/**
 * A Playlist in a list, on the Playlists tab and on a Content's screen: its tile, its name and what
 * it holds, then the avatars of
 * everyone else who has it, or a lock while it's private. It opens the Playlist's screen.
 */
export function PlaylistRow({
  playlist,
  isNew = false,
}: {
  playlist: Playlist;
  /** Whether it shows a New badge, as the Playlists tab does while it's Shared Unseen */
  isNew?: boolean;
}) {
  const {t} = useTranslation('core');
  const user = useCurrentUser();
  const playlistName = usePlaylistName();
  const contentCounts = useContentCounts();
  const sharingLine = useSharingLine();
  const name = playlistName(playlist);
  const counts = contentCounts(playlist.content_counts);
  const others = othersWithPlaylist(playlist, user.id);
  // The avatars and the lock mean nothing to screen readers: they read who has it instead
  const spokenTexts = [
    name,
    isNew ? t($ => $.core.playlists.new) : undefined,
    counts,
    sharingLine(playlist, user.id),
  ].filter(text => text !== undefined);

  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={spokenTexts.join(', ')}
      onPress={() => {
        openPlaylistScreen(playlist.id);
      }}
      className="flex-row items-center gap-4 px-4 py-2 active:bg-pressed focus:bg-accent"
    >
      <PlaylistTile playlist={playlist} />
      <View className="flex-1 gap-1">
        <View className="flex-row items-center gap-2">
          <Text numberOfLines={1} className="shrink text-base font-semibold text-foreground">
            {name}
          </Text>
          {isNew && <NewBadge>{t($ => $.core.playlists.new)}</NewBadge>}
        </View>
        <Text numberOfLines={1} className="text-sm text-muted-foreground">
          {counts}
        </Text>
      </View>
      <WhoHasIt others={others} />
    </Pressable>
  );
}

/**
 * A Playlist's square tile, as the web app's: the last added Content's poster, cropped, where the
 * Phoenix app showed the Playlist's icon, or a list while there's none. Screen readers skip it.
 */
function PlaylistTile({playlist}: {playlist: Playlist}) {
  const mutedForeground = String(useCSSVariable('--color-muted-foreground'));
  return (
    <View
      className="items-center justify-center overflow-hidden rounded-lg bg-secondary"
      style={{width: TILE_SIZE, height: TILE_SIZE}}
      accessibilityElementsHidden
      importantForAccessibility="no-hide-descendants"
    >
      {playlist.poster === null ? (
        <SymbolView
          name={{ios: 'list.bullet', android: 'list'}}
          tintColor={mutedForeground}
          size={20}
        />
      ) : (
        <SizedImage image={playlist.poster} style={{width: TILE_SIZE, height: TILE_SIZE}} />
      )}
    </View>
  );
}

/** The avatars of everyone else who has a Playlist, overlapping, or a lock while it's private. */
function WhoHasIt({others}: {others: readonly UserSummary[]}) {
  const subtleForeground = String(useCSSVariable('--color-subtle-foreground'));
  if (others.length === 0) {
    return (
      <View accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
        <SymbolView
          name={{ios: 'lock.fill', android: 'lock'}}
          tintColor={subtleForeground}
          size={16}
        />
      </View>
    );
  }

  return <UserAvatars users={others} />;
}
