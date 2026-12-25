/** The controls of what the TV plays, which the Remote and the TV bar lay out. */
import type {Image} from '@watchclub/api';
import {formatPosition, type Remote, SKIP_SECONDS} from '@watchclub/core/playback-sessions/remote';
import {SymbolView} from 'expo-symbols';
import {useRef, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {Platform, Pressable, Text, View} from 'react-native';
import {useCSSVariable} from 'uniwind';
import {SizedImage} from '@/components/contents/sized-image';
import {SeekSlider} from '@/components/playback-sessions/seek-slider';

/** Play or Pause: filled on the Remote, and only its symbol on the TV bar. */
export function PlayOrPauseButton({remote, isLarge}: {remote: Remote; isLarge: boolean}) {
  const {t} = useTranslation('core');
  const [foreground, primaryForeground] = useCSSVariable([
    '--color-foreground',
    '--color-primary-foreground',
  ]).map(value => String(value));
  const {isPaused, playOrPause} = remote;

  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={isPaused ? t($ => $.core.player.play) : t($ => $.core.player.pause)}
      onPress={playOrPause}
      className={`items-center justify-center rounded-full border border-transparent focus:border-ring ${
        isLarge
          ? 'size-16 bg-primary active:bg-primary-active'
          : 'size-touch-target active:bg-pressed'
      }`}
    >
      <SymbolView
        name={
          isPaused
            ? {ios: 'play.fill', android: 'play_arrow'}
            : {ios: 'pause.fill', android: 'pause'}
        }
        tintColor={isLarge ? primaryForeground : foreground}
        size={isLarge ? 32 : 24}
      />
    </Pressable>
  );
}

/** Back or Forward 10 seconds, which its symbol shows. */
export function SkipButton({remote, direction}: {remote: Remote; direction: 'back' | 'forward'}) {
  const {t} = useTranslation('core');
  const foreground = String(useCSSVariable('--color-foreground'));
  const isBack = direction === 'back';

  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={
        isBack
          ? t($ => $.core.player.backSeconds, {seconds: SKIP_SECONDS})
          : t($ => $.core.player.forwardSeconds, {seconds: SKIP_SECONDS})
      }
      onPress={() => {
        remote.skip(isBack ? -SKIP_SECONDS : SKIP_SECONDS);
      }}
      className="size-14 items-center justify-center rounded-full border border-transparent active:bg-pressed focus:border-ring"
    >
      <SymbolView
        name={
          isBack
            ? {ios: 'gobackward.10', android: 'replay_10'}
            : {ios: 'goforward.10', android: 'forward_10'}
        }
        tintColor={foreground}
        size={32}
      />
    </Pressable>
  );
}

/**
 * The seek bar, over the time played and the time left. A drag only moves the TV once it ends. On a
 * TV's own build, whose remote has nothing to drag with, it only shows the position. Screen readers
 * move the TV by as much as Back and Forward.
 */
export function SeekBar({remote}: {remote: Remote}) {
  const {t} = useTranslation('core');
  const {positionSeconds, durationSeconds, seek, skip} = remote;
  const [draggedTo, setDraggedTo] = useState<number | null>(null);
  // The drag can end before its last position is drawn
  const lastDraggedTo = useRef<number | null>(null);
  const shownSeconds = draggedTo ?? positionSeconds;
  const clock = formatPosition(shownSeconds);

  const dragTo = (seconds: number | null) => {
    lastDraggedTo.current = seconds;
    setDraggedTo(seconds);
  };

  return (
    <View>
      {/* The sliders would read a percentage, and SwiftUI's doesn't say when VoiceOver moved it */}
      <View
        accessible
        accessibilityRole="adjustable"
        accessibilityLabel={t($ => $.core.player.seek)}
        accessibilityValue={{text: clock}}
        accessibilityActions={[{name: 'decrement'}, {name: 'increment'}]}
        onAccessibilityAction={({nativeEvent}) => {
          skip(nativeEvent.actionName === 'increment' ? SKIP_SECONDS : -SKIP_SECONDS);
        }}
      >
        <View accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
          {Platform.isTV ? (
            <PositionLine remote={remote} />
          ) : (
            <SeekSlider
              positionSeconds={shownSeconds}
              durationSeconds={durationSeconds}
              onDrag={dragTo}
              onDragEnd={() => {
                if (lastDraggedTo.current !== null) {
                  seek(lastDraggedTo.current);
                  dragTo(null);
                }
              }}
            />
          )}
        </View>
      </View>
      <View className="flex-row justify-between">
        <Text className="text-xs text-muted-foreground tabular-nums">{clock}</Text>
        {/* i18next-instrument-ignore: a sign, the same in every language */}
        <Text className="text-xs text-muted-foreground tabular-nums">
          {`-${formatPosition(durationSeconds - shownSeconds)}`}
        </Text>
      </View>
    </View>
  );
}

/** A thin line of how far the TV is in the video. */
export function PositionLine({remote, className = ''}: {remote: Remote; className?: string}) {
  const {positionSeconds, durationSeconds} = remote;
  return (
    <View className={`h-1 bg-border ${className}`}>
      <View
        className="h-full bg-primary"
        style={{width: `${(positionSeconds / durationSeconds) * 100}%`}}
      />
    </View>
  );
}

/** The wide picture of what plays, on a grey background until it loads, or without one. */
export function VideoPicture({image, className = ''}: {image: Image | null; className?: string}) {
  return (
    <View className={`aspect-video overflow-hidden bg-accent ${className}`}>
      {image && <SizedImage image={image} style={{flex: 1}} />}
    </View>
  );
}
