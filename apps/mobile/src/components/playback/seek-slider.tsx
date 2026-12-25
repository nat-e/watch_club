import {formatPosition, SKIP_SECONDS} from '@watchclub/core/playback-sessions/remote';
import {useRef} from 'react';
import {useTranslation} from 'react-i18next';
import {Platform, View} from 'react-native';
import {NativeSlider} from '@/components/playback/native-slider';
import {PositionLine} from '@/components/playback/position-line';

/**
 * The slider that moves a video, of the Player and of the Remote. A drag only moves the video once it
 * ends: its parent keeps where it is meanwhile, to show the scene there. On a TV's own build, whose
 * remote has nothing to drag with, it only shows the position. Screen readers move the video by as
 * much as Back and Forward.
 */
export function SeekSlider({
  positionSeconds,
  durationSeconds,
  trackColor,
  onDrag,
  onSeek,
  onSkip,
}: {
  /** The position the User drags to, else the video's */
  positionSeconds: number;
  /** 0 while the video loads */
  durationSeconds: number;
  /** The color of what's left of the video, for the background the slider is on */
  trackColor: string;
  /** Takes the position the User drags to, then null once they let go */
  onDrag: (seconds: number | null) => void;
  /** Moves the video there */
  onSeek: (seconds: number) => void;
  /** Moves the video by some seconds, back when they're negative */
  onSkip: (seconds: number) => void;
}) {
  const {t} = useTranslation('core');
  // The drag can end before its last position is drawn
  const lastDraggedTo = useRef<number | null>(null);

  return (
    // The platforms' sliders would read a percentage, and SwiftUI's doesn't say when VoiceOver moved it
    <View
      accessible
      accessibilityRole="adjustable"
      accessibilityLabel={t($ => $.core.player.seek)}
      accessibilityValue={{text: formatPosition(positionSeconds)}}
      accessibilityActions={[{name: 'decrement'}, {name: 'increment'}]}
      onAccessibilityAction={({nativeEvent}) => {
        onSkip(nativeEvent.actionName === 'increment' ? SKIP_SECONDS : -SKIP_SECONDS);
      }}
    >
      <View accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
        {Platform.isTV ? (
          <PositionLine positionSeconds={positionSeconds} durationSeconds={durationSeconds} />
        ) : (
          <NativeSlider
            positionSeconds={positionSeconds}
            durationSeconds={durationSeconds}
            trackColor={trackColor}
            onDrag={seconds => {
              lastDraggedTo.current = seconds;
              onDrag(seconds);
            }}
            onDragEnd={() => {
              if (lastDraggedTo.current !== null) {
                onSeek(lastDraggedTo.current);
                lastDraggedTo.current = null;
                onDrag(null);
              }
            }}
          />
        )}
      </View>
    </View>
  );
}
