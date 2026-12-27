import type {ScreenKind} from '@watchclub/api';
import {useRemote} from '@watchclub/core/playback-sessions/remote';
import {router} from 'expo-router';
import {SymbolView, type SymbolViewProps} from 'expo-symbols';
import {useTranslation} from 'react-i18next';
import {Pressable, Text, View} from 'react-native';
import {toast} from 'sonner-native';
import {useCSSVariable} from 'uniwind';
import {PositionLine} from '@/components/playback/position-line';
import {PlayOrPauseButton, VideoPicture} from '@/components/playback-sessions/screen-controls';

const SCREEN_SYMBOLS: Record<ScreenKind, SymbolViewProps['name']> = {
  browser: {ios: 'desktopcomputer', android: 'computer'},
  phone: {ios: 'iphone', android: 'smartphone'},
  tv: {ios: 'tv', android: 'cast'},
};

/**
 * The Screen bar: what the Screen that the Remote controls plays, with Play or Pause, over every tab. It
 * opens the Remote.
 */
export function ScreenBar() {
  const {t} = useTranslation('core');
  const mutedForeground = String(useCSSVariable('--color-muted-foreground'));
  const remote = useRemote(message => {
    toast.error(message);
  });
  if (!remote) {
    return null;
  }

  const {screen, isPaused, titles, image} = remote;
  const screenLine = isPaused
    ? t($ => $.core.remote.pausedOnScreen, {screen: screen.name})
    : screen.name;
  return (
    <View className="flex-row items-center gap-related px-group">
      <Pressable
        accessibilityRole="button"
        // Without the symbol's name
        accessibilityLabel={[titles.oneLine, screenLine].join(', ')}
        accessibilityHint={t($ => $.core.remote.open)}
        onPress={() => {
          router.push('/remote');
        }}
        className="flex-1 flex-row items-center gap-related rounded-control py-1.5 active:opacity-70 focus:bg-accent"
      >
        <View className="overflow-hidden rounded-sm">
          <VideoPicture image={image} width={64} />
          <PositionLine
            positionSeconds={remote.positionSeconds}
            durationSeconds={remote.durationSeconds}
            className="absolute inset-x-0 bottom-0"
          />
        </View>
        <View className="flex-1">
          <Text numberOfLines={1} className="text-sm font-semibold text-foreground">
            {titles.oneLine}
          </Text>
          <View className="flex-row items-center gap-tight">
            <SymbolView name={SCREEN_SYMBOLS[screen.kind]} tintColor={mutedForeground} size={14} />
            <Text numberOfLines={1} className="shrink text-xs text-muted-foreground">
              {screenLine}
            </Text>
          </View>
        </View>
      </Pressable>
      <PlayOrPauseButton remote={remote} isLarge={false} />
    </View>
  );
}
