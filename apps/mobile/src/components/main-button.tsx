import {Button, Text as NativeText} from '@expo/ui';
import {clip, background as composeBackground, height} from '@expo/ui/jetpack-compose/modifiers';
import {
  buttonBorderShape,
  controlSize,
  frame,
  shapes,
  background as swiftUiBackground,
} from '@expo/ui/swift-ui/modifiers';
import {useCSSVariable} from 'uniwind';
import {Host} from '@/components/host';

/** The platform's filled button, as wide as the screen's content, and disabled without `onPress`. */
export function MainButton({label, onPress}: {label: string; onPress?: () => void}) {
  const background = String(useCSSVariable('--color-background'));
  return (
    <Host matchContents={{vertical: true}} style={{width: '100%', maxWidth: 384}}>
      <Button
        variant="filled"
        disabled={onPress === undefined}
        onPress={onPress ?? (() => undefined)}
        // On the page's background, in the button's pill shape, so the backdrop doesn't show
        // through its see-through disabled fill: Android's, then iOS's. On Android, it's as tall
        // as its touch area, which the background would otherwise show around it as a dark ring
        modifiers={[
          height(48),
          clip({type: 'circle'}),
          composeBackground(background),
          controlSize('large'),
          buttonBorderShape('capsule'),
          swiftUiBackground(background, shapes.capsule()),
        ]}
      >
        {/* iOS sizes a button after its label */}
        <NativeText modifiers={[frame({maxWidth: Number.POSITIVE_INFINITY})]}>{label}</NativeText>
      </Button>
    </Host>
  );
}
