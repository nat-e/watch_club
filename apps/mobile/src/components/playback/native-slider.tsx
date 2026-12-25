import {Slider} from '@expo/ui/swift-ui';
import {disabled} from '@expo/ui/swift-ui/modifiers';
import {useRef} from 'react';
import {Host} from '@/components/host';

/** The platform's slider of a position in a video, which `SeekSlider` describes to screen readers. */
export interface NativeSliderProps {
  positionSeconds: number;
  /** 0 while the video loads, when the slider doesn't move */
  durationSeconds: number;
  /** The color of what's left of the video, for the background the slider is on */
  trackColor: string;
  /** Follows the User's finger */
  onDrag: (positionSeconds: number) => void;
  /** Ends the drag once the User lifts their finger */
  onDragEnd: () => void;
}

/** SwiftUI's slider, which has its own track color. Android has its own file. */
export function NativeSlider({
  positionSeconds,
  durationSeconds,
  onDrag,
  onDragEnd,
}: NativeSliderProps) {
  // SwiftUI can send the last value after the end of the drag, which would start another one
  const isDragging = useRef(false);
  // SwiftUI stops the app on an empty range
  const max = Math.max(durationSeconds, 1);

  return (
    <Host matchContents={{vertical: true}} style={{width: '100%'}}>
      <Slider
        // While the video loads, the position is past the end. The slider would stop there, and stay
        // there once it knows the end, until the position changes
        value={Math.min(positionSeconds, max)}
        min={0}
        max={max}
        modifiers={[disabled(durationSeconds === 0)]}
        onValueChange={seconds => {
          if (isDragging.current) {
            onDrag(seconds);
          }
        }}
        onEditingChanged={isEditing => {
          isDragging.current = isEditing;
          if (!isEditing) {
            onDragEnd();
          }
        }}
      />
    </Host>
  );
}
