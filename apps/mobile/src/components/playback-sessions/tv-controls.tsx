/** The controls of what the Screen plays, which the Remote and the TV bar lay out. */
import type {Image} from '@watchclub/api';
import {formatPosition, SKIP_SECONDS} from '@watchclub/core/playback/player';
import type {Thumbnail} from '@watchclub/core/playback/thumbnails';
import type {Remote} from '@watchclub/core/playback-sessions/remote';
import {SymbolView} from 'expo-symbols';
import {useTranslation} from 'react-i18next';
import {Pressable, Text, View} from 'react-native';
import {useCSSVariable} from 'uniwind';
import {SizedImage} from '@/components/contents/sized-image';
import {SeekSlider} from '@/components/playback/seek-slider';
import {ThumbnailImage} from '@/components/playback/thumbnail';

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
 * The seek bar, over the time played and the time left. A drag only moves the Screen once it ends: its
 * parent keeps where it is meanwhile, for the picture to show the scene there.
 */
export function SeekBar({
  remote,
  draggedTo,
  onDrag,
}: {
  remote: Remote;
  /** The position the User drags to, in seconds, or null while they don't */
  draggedTo: number | null;
  onDrag: (seconds: number | null) => void;
}) {
  const border = String(useCSSVariable('--color-border'));
  const {positionSeconds, durationSeconds, seek, skip} = remote;
  const shownSeconds = draggedTo ?? positionSeconds;

  return (
    <View>
      <SeekSlider
        positionSeconds={shownSeconds}
        durationSeconds={durationSeconds}
        trackColor={border}
        onDrag={onDrag}
        onSeek={seek}
        onSkip={skip}
      />
      <View className="flex-row justify-between">
        <Text className="text-xs text-muted-foreground tabular-nums">
          {formatPosition(shownSeconds)}
        </Text>
        {/* i18next-instrument-ignore: a sign, the same in every language */}
        <Text className="text-xs text-muted-foreground tabular-nums">
          {`-${formatPosition(durationSeconds - shownSeconds)}`}
        </Text>
      </View>
    </View>
  );
}

/** The wide picture of what plays, or a scene of it, on a grey background until it loads. */
export function VideoPicture({
  image,
  scene,
  width,
  className = '',
}: {
  image: Image | null;
  /** The Thumbnail that shows in place of the picture, whole */
  scene?: Thumbnail;
  /** In points */
  width: number;
  className?: string;
}) {
  return (
    <View className={`aspect-video overflow-hidden bg-accent ${className}`} style={{width}}>
      {scene ? (
        <View className="flex-1 items-center justify-center bg-black">
          <ThumbnailImage thumbnail={scene} maxWidth={width} maxHeight={(width * 9) / 16} />
        </View>
      ) : (
        image && <SizedImage image={image} style={{flex: 1}} />
      )}
    </View>
  );
}
