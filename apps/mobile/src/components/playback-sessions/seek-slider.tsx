import {Slider} from '@expo/ui/swift-ui';
import {useRef} from 'react';
import {Host} from '@/components/host';

/** The slider of the TV's position in the video, which `SeekBar` describes to screen readers. */
export interface SeekSliderProps {
  positionSeconds: number;
  durationSeconds: number;
  /** Follows the User's finger */
  onDrag: (positionSeconds: number) => void;
  /** Ends the drag once the User lifts their finger */
  onDragEnd: () => void;
}

/** SwiftUI's slider. Android has its own file. */
export function SeekSlider({positionSeconds, durationSeconds, onDrag, onDragEnd}: SeekSliderProps) {
  // SwiftUI can send the last value after the end of the drag, which would start another one
  const isDragging = useRef(false);

  return (
    <Host matchContents={{vertical: true}} style={{width: '100%'}}>
      <Slider
        value={positionSeconds}
        min={0}
        max={durationSeconds}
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
