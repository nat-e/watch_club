import {Button, Icon, type IconProps, Row, Text} from '@expo/ui';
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

/** The size of the symbol, in points */
const SYMBOL_SIZE = 20;

/**
 * The platform's filled button, as wide as the screen's content, with the symbol of its action before
 * its label, and disabled without `onPress`.
 */
export function MainButton({
  label,
  symbol,
  onPress,
}: {
  label: string;
  symbol: IconProps['name'];
  onPress?: () => void;
}) {
  const background = String(useCSSVariable('--color-background'));
  const primaryForeground = String(useCSSVariable('--color-primary-foreground'));
  // iOS would write in white on the pink. Disabled, the platform's own faded color
  const color = onPress === undefined ? undefined : primaryForeground;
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
        {/* iOS sizes a button after its content */}
        <Row
          alignment="center"
          spacing={8}
          modifiers={[frame({maxWidth: Number.POSITIVE_INFINITY})]}
        >
          <Icon name={symbol} size={SYMBOL_SIZE} color={color} />
          <Text numberOfLines={1} textStyle={{color, fontSize: 16, fontWeight: '600'}}>
            {label}
          </Text>
        </Row>
      </Button>
    </Host>
  );
}
