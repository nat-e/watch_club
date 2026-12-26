import {Label, Picker, Text} from '@expo/ui/swift-ui';
import {disabled as disable, labelsHidden, pickerStyle, tag} from '@expo/ui/swift-ui/modifiers';
import {type ComponentProps, type ReactNode, useState} from 'react';
import type {ImageSourcePropType} from 'react-native';

/** A symbol of each platform's own set. */
export interface RowSymbol {
  ios: NonNullable<ComponentProps<typeof Label>['systemImage']>;
  /** From `@expo/material-symbols` */
  android: ImageSourcePropType;
}

/** The options to pick one from, and the one picked, which can be none of them at first. */
export interface Choice<T> {
  /** The name of what's picked, which screen readers announce */
  label: string;
  options: ReadonlyArray<{value: T; label: string; symbol?: RowSymbol}>;
  value: T | null;
  /** Takes the option picked. When saving it fails, it rejects, and the caller shows the failure */
  // biome-ignore lint/suspicious/noConfusingVoidType: a caller that saves nothing returns nothing
  onChange: (value: T) => void | Promise<unknown>;
  disabled?: boolean;
}

/**
 * Returns the rows of a `FieldGroup.Section` that pick one of the options, as the platform's
 * Settings app lists them: checkmarks on iOS, radio buttons on Android. A function rather than a
 * component, as Android's section only draws the rows it's given directly.
 */
export function choiceRows<T>(choice: Choice<T>): ReactNode {
  return <InlinePicker {...choice} />;
}

/** SwiftUI's picker, which lists the options in the section with a checkmark on the picked one. */
function InlinePicker<T>({label, options, value, onChange, disabled = false}: Choice<T>) {
  // SwiftUI keeps the option picked even when saving it fails: a new key starts it again from
  // `value`
  const [failures, setFailures] = useState(0);
  return (
    <Picker
      key={failures}
      label={label}
      // The options are tagged with their position, as SwiftUI only takes text and numbers
      selection={options.findIndex(option => option.value === value)}
      onSelectionChange={(index: number) => {
        const picked = options[index];
        if (picked) {
          Promise.resolve(onChange(picked.value)).catch(() => {
            setFailures(count => count + 1);
          });
        }
      }}
      modifiers={[pickerStyle('inline'), labelsHidden(), disable(disabled)]}
    >
      {options.map(({label: name, symbol}, index) =>
        symbol ? (
          <Label key={name} title={name} systemImage={symbol.ios} modifiers={[tag(index)]} />
        ) : (
          <Text key={name} modifiers={[tag(index)]}>
            {name}
          </Text>
        ),
      )}
    </Picker>
  );
}
