import {Slider} from '@expo/ui/jetpack-compose';
import {Host} from '@/components/host';
import type {NativeSliderProps} from '@/components/playback/native-slider';

/** Material's slider. */
export function NativeSlider({
  positionSeconds,
  durationSeconds,
  trackColor,
  onDrag,
  onDragEnd,
}: NativeSliderProps) {
  return (
    <Host matchContents={{vertical: true}} style={{width: '100%'}}>
      <Slider
        value={positionSeconds}
        // Compose stops the app on an empty range
        max={Math.max(durationSeconds, 1)}
        enabled={durationSeconds > 0}
        colors={{inactiveTrackColor: trackColor}}
        onValueChange={onDrag}
        onValueChangeFinished={onDragEnd}
      />
    </Host>
  );
}
