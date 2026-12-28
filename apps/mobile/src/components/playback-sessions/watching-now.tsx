import type {WatchingNowRow} from '@watchclub/core/playback-sessions/watching-now';
import {useTranslation} from 'react-i18next';
import {Pressable, Text, View} from 'react-native';
import {UserAvatar} from '@/components/accounts/user-avatar';
import {openContentScreen} from '@/components/contents/content-screen';
import {Poster} from '@/components/contents/poster';

/**
 * The Users Watching Now on Home, as on the web app: a row each, which opens what they watch.
 * Nothing when there are none.
 */
export function WatchingNowSection({rows}: {rows: readonly WatchingNowRow[]}) {
  const {t} = useTranslation('core');
  if (rows.length === 0) {
    return null;
  }

  return (
    <View className="gap-1">
      <Text accessibilityRole="header" className="px-4 font-heading text-xl text-foreground">
        {t($ => $.core.home.watchingNow)}
      </Text>
      {rows.map(row => (
        <WatcherRow key={row.user.id} {...row} />
      ))}
    </View>
  );
}

/** A User Watching Now: their avatar with a dot, what they watch, their name or "You", and its poster. */
function WatcherRow({user, content, details}: WatchingNowRow) {
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={[content.title, details].join(', ')}
      onPress={() => {
        openContentScreen(content);
      }}
      className="flex-row items-center gap-4 px-4 py-2 active:bg-pressed focus:bg-accent"
    >
      {/* Outside the avatar, which clips what's inside it */}
      <View>
        <UserAvatar user={user} size="lg" />
        <View className="absolute -right-0.5 -bottom-0.5 size-3.5 rounded-full border-2 border-background bg-highlight" />
      </View>
      <View className="flex-1">
        <Text numberOfLines={1} className="text-base font-semibold text-foreground">
          {content.title}
        </Text>
        <Text numberOfLines={1} className="text-sm text-muted-foreground">
          {details}
        </Text>
      </View>
      <Poster image={content.poster} width={40} />
    </Pressable>
  );
}
