import type {LibraryContent} from '@watchclub/api';
import {useWatchBadge, type WatchBadge} from '@watchclub/core/watch-progress/watch-progress';
import {Pressable, Text, View} from 'react-native';
import {openContentScreen} from '@/components/contents/content-screen';
import {Poster, PosterOverlay} from '@/components/contents/poster';
import {WatchBadgeSymbol} from '@/components/contents/watch-badge-symbol';
import {PlayOrRequestCircle} from '@/components/requests/play-or-request-button';

/**
 * The poster of a Content in the Library, in Browse and on Home, `width` points wide, with its title
 * under it, which opens its screen. Its Play or Request button sits on the poster, and its badge
 * once the User started it, as on the web app's.
 */
export function LibraryPoster({content, width}: {content: LibraryContent; width: number}) {
  const watchBadge = useWatchBadge(content);
  return (
    <View style={{width}} className="gap-1">
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={content.title}
        accessibilityValue={watchBadge ? {text: watchBadge.label} : undefined}
        onPress={() => {
          openContentScreen(content);
        }}
        className="rounded-lg active:opacity-70 focus:bg-accent"
      >
        <Poster image={content.poster} width={width} />
      </Pressable>
      <PosterOverlay>
        <PlayOrRequestCircle content={content} />
      </PosterOverlay>
      {watchBadge && <PosterWatchBadge badge={watchBadge} />}
      <Text className="text-xs text-muted-foreground" numberOfLines={1}>
        {content.title}
      </Text>
    </View>
  );
}

/**
 * A check over the poster of a Content the User watched, or a half circle on one in progress. The
 * poster reads its label, and takes its taps.
 */
function PosterWatchBadge({badge}: {badge: WatchBadge}) {
  return (
    <View
      pointerEvents="none"
      accessibilityElementsHidden
      importantForAccessibility="no-hide-descendants"
      className="absolute top-1.5 right-1.5 size-6 items-center justify-center rounded-full bg-black/80"
    >
      <WatchBadgeSymbol isWatched={badge.isWatched} size={14} />
    </View>
  );
}
