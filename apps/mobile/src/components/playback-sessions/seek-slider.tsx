import {Slider} from '@expo/ui/swift-ui';
import {Host} from '@/components/host';

/** The slider of the TV's position in the video, which `SeekBar` describes to screen readers. */
export interface SeekSliderProps {
  positionSeconds: number;
  durationSeconds: number;
  /** Follows the User's finger */
  onDrag: (positionSeconds: number) => void;
  /** Called once the User lifts their finger */
  onDragEnd: () => void;
}

/** SwiftUI's slider. Android has its own file. */
export function SeekSlider({positionSeconds, durationSeconds, onDrag, onDragEnd}: SeekSliderProps) {
  return (
    <Host matchContents={{vertical: true}} style={{width: '100%'}}>
      <Slider
        value={positionSeconds}
        min={0}
        max={durationSeconds}
        onValueChange={onDrag}
        onEditingChanged={isEditing => {
          if (!isEditing) {
            onDragEnd();
          }
        }}
      />
    </Host>
  );
}
