import type {Content} from '@watchclub/api';
import {useWatchers, type WatcherCard} from '@watchclub/core/watch-progress/watch-progress';
import {useTranslation} from 'react-i18next';
import {Text, View} from 'react-native';
import {UserAvatar} from '@/components/accounts/user-avatar';
import {WatchBadgeSymbol} from '@/components/contents/watch-badge-symbol';
import {ScrollRow} from '@/components/scroll-row';

/**
 * The Content's Watchers, on its screen: the last watched first, in a row that scrolls sideways.
 * Nothing until they load, or when that fails.
 */
export function WatchersSection({content}: {content: Content}) {
  const {t} = useTranslation('core');
  const {heading, watchers} = useWatchers(content);
  if (watchers === null) {
    return null;
  }

  return (
    <View className="gap-3 pt-4">
      <Text accessibilityRole="header" className="px-4 font-heading text-xl text-foreground">
        {heading}
      </Text>
      {watchers.length === 0 ? (
        <Text className="px-4 text-sm text-muted-foreground">
          {t($ => $.core.watchProgress.nobodyYet)}
        </Text>
      ) : (
        <ScrollRow contentContainerClassName="gap-4 px-4">
          {watchers.map(watcher => (
            <WatcherTile key={watcher.user.id} {...watcher} />
          ))}
        </ScrollRow>
      )}
    </View>
  );
}

/** A Watcher: their avatar with its badge, their name, whether they finished it, and when. */
function WatcherTile({user, name, badge, lastWatched}: WatcherCard) {
  return (
    <View
      accessible
      accessibilityLabel={[name, badge.label, lastWatched].join(', ')}
      className="w-24 items-center gap-2"
    >
      {/* Outside the avatar, which clips what's inside it */}
      <View>
        <UserAvatar user={user} size="lg" />
        <View className="absolute -right-1 -bottom-1 size-5 items-center justify-center rounded-full border-2 border-background bg-card">
          <WatchBadgeSymbol isWatched={badge.isWatched} size={12} />
        </View>
      </View>
      <View className="w-full items-center">
        <Text numberOfLines={2} className="text-center text-sm font-semibold text-foreground">
          {name}
        </Text>
        <Text className="text-center text-xs text-muted-foreground">{badge.label}</Text>
        <Text className="text-center text-xs text-subtle-foreground">{lastWatched}</Text>
      </View>
    </View>
  );
}
