/** The phone's prompts of the Player, over the video, in the web Player's layout. */
import type {Marker} from '@watchclub/api';
import type {AutomaticNext, NextCountdown} from '@watchclub/core/playback/next-countdown';
import {usePlayerPrompt} from '@watchclub/core/playback/prompts';
import {SymbolView} from 'expo-symbols';
import type {ReactNode} from 'react';
import {useTranslation} from 'react-i18next';
import {Pressable, Text, View} from 'react-native';
import Animated from 'react-native-reanimated';
import {useAnnouncement} from '@/components/text';

/** The time between two positions of the video, which the fill takes to go from one to the next */
const FILL_MS = 1000;

/**
 * The buttons that the Player offers at some moments of the video, whether the controls show or not:
 * the countdown to the next Media File, else the one that skips the Intro or the Recap.
 */
export function PlayerPrompts({
  markers,
  automaticNext,
  positionSeconds,
  durationSeconds,
  isHidden,
  onSeek,
}: {
  markers: Marker[];
  automaticNext: AutomaticNext;
  positionSeconds: number;
  /** The length of the video, or 0 while it loads, when it can't move yet */
  durationSeconds: number;
  /** Whether something else takes their place, such as the Thumbnail of the seek bar */
  isHidden: boolean;
  /** Moves the video to a second of it */
  onSeek: (seconds: number) => void;
}) {
  const prompt = usePlayerPrompt(automaticNext, {
    markers,
    durationSeconds,
    positionSeconds,
    isHidden,
  });
  useAnnouncement(prompt?.kind === 'countdown' ? prompt.countdown.announcement : undefined);

  return (
    <View pointerEvents="box-none" className="mx-2 flex-row justify-end gap-related">
      {prompt?.kind === 'countdown' && <CountdownPills countdown={prompt.countdown} />}
      {prompt?.kind === 'skip' && (
        <Pill
          label={prompt.skipButton.label}
          onPress={() => {
            onSeek(prompt.skipButton.skipTo);
          }}
        >
          <SkipSymbol />
        </Pill>
      )}
    </View>
  );
}

/** The pill that plays the next Media File, which fills up until the Player does, and Cancel. */
function CountdownPills({countdown}: {countdown: NextCountdown}) {
  const {t} = useTranslation('core');
  const {label, progress, play, cancel} = countdown;

  return (
    <>
      <Pill label={label} onPress={play} canShrink>
        <Animated.View
          className="absolute inset-y-0 left-0 bg-black/20"
          style={{
            width: `${progress * 100}%`,
            transitionProperty: 'width',
            // At once when it starts again
            transitionDuration: progress === 0 ? 0 : FILL_MS,
            transitionTimingFunction: 'linear',
          }}
        />
        <SkipSymbol />
      </Pill>
      <Pill label={t($ => $.core.controls.cancel)} onPress={cancel} />
    </>
  );
}

/** A button over the video: its label, after its children. */
function Pill({
  label,
  onPress,
  canShrink = false,
  children,
}: {
  label: string;
  onPress: () => void;
  /** Whether its label is cut when there's no room for it */
  canShrink?: boolean;
  children?: ReactNode;
}) {
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      onPress={onPress}
      className={`h-12 flex-row items-center gap-1.5 overflow-hidden rounded-full bg-white px-4 active:bg-white/80 ${canShrink ? 'shrink' : 'shrink-0'}`}
    >
      {children}
      <Text numberOfLines={1} className="shrink font-semibold text-black text-sm">
        {label}
      </Text>
    </Pressable>
  );
}

function SkipSymbol() {
  return (
    <SymbolView
      name={{ios: 'forward.end.fill', android: 'skip_next'}}
      tintColor="black"
      size={20}
    />
  );
}
