import {ListItem, Picker} from '@expo/ui';
import type {ReactNode} from 'react';
import type {PickerRowProps} from '@/components/lists/picker-row';

/**
 * Returns the row of a `FieldGroup.Section` that picks one of a few options from a menu, as
 * Material 3 shows them: the label, then a dropdown field with the option picked under it, which
 * opens the menu. A function rather than a component, as the section only draws the rows it's
 * given directly.
 */
export function pickerRow<T extends string>({
  label,
  accessibilityLabel,
  options,
  value,
  onChange,
  disabled = false,
}: PickerRowProps<T>): ReactNode {
  return (
    <ListItem
      key={label}
      supportingText={
        <Picker
          selectedValue={value}
          onValueChange={onChange}
          enabled={!disabled}
          accessibilityLabel={accessibilityLabel ?? label}
        >
          {options.map(option => (
            <Picker.Item key={option.value} label={option.label} value={option.value} />
          ))}
        </Picker>
      }
    >
      {label}
    </ListItem>
  );
}
