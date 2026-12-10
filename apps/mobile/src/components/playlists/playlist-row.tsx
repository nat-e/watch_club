import type {Playlist, UserSummary} from '@watchclub/api';
import {useCurrentUser} from '@watchclub/core/accounts/current-user';
import {othersWithPlaylist} from '@watchclub/core/playlists/playlists';
import {useContentCounts, usePlaylistName, useSharingLine} from '@watchclub/core/playlists/words';
import {router} from 'expo-router';
import {SymbolView} from 'expo-symbols';
import {useTranslation} from 'react-i18next';
import {Pressable, Text, View} from 'react-native';
import {useCSSVariable} from 'uniwind';
import {Poster} from '@/components/contents/poster';
import {UserAvatar} from '@/components/conversations/people';
import {NewBadge} from '@/components/new-badge';

/** The width of a Playlist's poster in a list, in points */
const POSTER_WIDTH = 48;

/** Opens the Playlist's screen, in the Playlists tab, which holds the Playlists. */
export function openPlaylistScreen(playlistId: string): void {
  router.push({pathname: '/playlists/[id]', params: {id: playlistId}});
}

/**
 * A Playlist in a list, on the Playlists tab and on a Content's screen: the poster of its last
 * added Content, its name and what it holds, then the avatars of everyone else who has it, or a
 * lock while it's private. It opens the Playlist's screen.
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
      <PlaylistPoster playlist={playlist} />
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
 * A Playlist's poster: the one of its last added Content, or a placeholder with a list while it's
 * empty or its Content has none.
 */
function PlaylistPoster({playlist}: {playlist: Playlist}) {
  const subtleForeground = String(useCSSVariable('--color-subtle-foreground'));
  if (playlist.poster !== null) {
    return <Poster image={playlist.poster} width={POSTER_WIDTH} />;
  }

  return (
    <View
      className="aspect-2/3 items-center justify-center rounded-lg bg-accent"
      style={{width: POSTER_WIDTH}}
      accessibilityElementsHidden
      importantForAccessibility="no-hide-descendants"
    >
      <SymbolView
        name={{ios: 'list.bullet', android: 'list'}}
        tintColor={subtleForeground}
        size={20}
      />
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

  return (
    <View className="flex-row">
      {others.map((other, index) => (
        <View key={other.id} className={index > 0 ? '-ml-1.5' : undefined}>
          <UserAvatar user={other} size="sm" />
        </View>
      ))}
    </View>
  );
}
