import {Pressable, Text} from 'react-native';

/** The look of a chip: `chip` for a filter, pink when it's on, or `pill` for a view, grey then. */
export type ChipVariant = 'chip' | 'pill';

/** A pill that turns on or off when pressed, drawn like the web app's chips or pills. */
export function Chip({
  role,
  label,
  isOn,
  onPress,
  variant = 'chip',
}: {
  /** `radio` when it's one of several that turn each other off, `checkbox` when it's on its own */
  role: 'radio' | 'checkbox';
  label: string;
  isOn: boolean;
  onPress: () => void;
  variant?: ChipVariant;
}) {
  const classes = variantClasses(variant, isOn);
  return (
    <Pressable
      accessibilityRole={role}
      accessibilityState={{checked: isOn}}
      onPress={onPress}
      // Up to its row's edges, for fingers
      hitSlop={{top: 8, bottom: 8}}
      // The border shows which one a TV's remote is on, whether it's on or not
      className={`rounded-full border px-4 py-1.5 focus:border-ring ${classes.pill}`}
    >
      <Text className={`text-sm font-semibold ${classes.text}`}>{label}</Text>
    </Pressable>
  );
}

/** Returns the colors of a chip or a pill, on or off: its border and background, and its text. */
function variantClasses(variant: ChipVariant, isOn: boolean): {pill: string; text: string} {
  if (!isOn) {
    return {
      pill: `${variant === 'chip' ? 'border-input' : 'border-transparent'} active:bg-pressed focus:bg-accent`,
      text: 'text-muted-foreground',
    };
  }
  switch (variant) {
    case 'chip':
      return {pill: 'border-primary-border bg-primary-subtle', text: 'text-primary'};
    case 'pill':
      return {pill: 'border-transparent bg-selected', text: 'text-foreground'};
  }
}
