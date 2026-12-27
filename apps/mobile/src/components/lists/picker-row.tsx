import {Picker, Text} from '@expo/ui/swift-ui';
import {disabled as disable, pickerStyle, tag} from '@expo/ui/swift-ui/modifiers';
import type {ReactNode} from 'react';

/** A setting that picks one of a few options from a menu, and the one picked. */
export interface PickerRowProps<T extends string> {
  label: string;
  /**
   * The name screen readers read for the menu on Android, whose dropdown shows no label of its own.
   * iOS reads the label, then the option picked
   */
  accessibilityLabel?: string;
  options: ReadonlyArray<{value: T; label: string}>;
  value: T;
  onChange: (value: T) => void;
  disabled?: boolean;
}

/**
 * Returns the row of a `FieldGroup.Section` that picks one of a few options from a menu, as the
 * platform's Settings app shows them: on iOS, the label on the left, and on the right the option
 * picked, which opens the menu. A function rather than a component, as Android's section only
 * draws the rows it's given directly.
 */
export function pickerRow<T extends string>({
  label,
  options,
  value,
  onChange,
  disabled = false,
}: PickerRowProps<T>): ReactNode {
  return (
    <Picker
      key={label}
      label={label}
      selection={value}
      onSelectionChange={(picked: T) => {
        onChange(picked);
      }}
      modifiers={[pickerStyle('menu'), disable(disabled)]}
    >
      {options.map(option => (
        <Text key={option.value} modifiers={[tag(option.value)]}>
          {option.label}
        </Text>
      ))}
    </Picker>
  );
}
