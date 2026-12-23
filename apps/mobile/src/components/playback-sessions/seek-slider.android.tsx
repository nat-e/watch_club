import {Slider} from '@expo/ui/jetpack-compose';
import {useCSSVariable} from 'uniwind';
import {Host} from '@/components/host';
import type {SeekSliderProps} from '@/components/playback-sessions/seek-slider';

/** Material's slider. */
export function SeekSlider({positionSeconds, durationSeconds, onDrag, onDragEnd}: SeekSliderProps) {
  const border = String(useCSSVariable('--color-border'));
  return (
    <Host matchContents={{vertical: true}} style={{width: '100%'}}>
      <Slider
        value={positionSeconds}
        max={durationSeconds}
        colors={{inactiveTrackColor: border}}
        onValueChange={onDrag}
        onValueChangeFinished={onDragEnd}
      />
    </Host>
  );
}
