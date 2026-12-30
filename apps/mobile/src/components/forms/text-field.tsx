import {Column, Text, TextInput, type TextInputRef} from '@expo/ui';
import {
  background,
  contentShape,
  font,
  frame,
  onTapGesture,
  padding,
  shapes,
  strokeBorder,
} from '@expo/ui/swift-ui/modifiers';
import {type Ref, useImperativeHandle, useRef, useState} from 'react';
import {useCSSVariable} from 'uniwind';
import {TEXT_FIELD_PROPS, type TextFieldPurpose} from '@/components/forms/text-field-purpose';
import {Feedback} from '@/components/text';

/** A text field that the keyboard's next key can move to. */
export interface FocusableField {
  focus: () => void;
}

/** A labelled text field, with its error or hint. */
export interface TextFieldProps {
  label: string;
  purpose: TextFieldPurpose;
  error?: string;
  hint?: string;
  defaultValue?: string;
  onChangeText: (text: string) => void;
  onBlur?: () => void;
  placeholder?: string;
  autoFocus?: boolean;
  returnKeyType?: 'next' | 'go';
  onSubmitEditing?: () => void;
  ref?: Ref<FocusableField>;
}

/** The width of the halo around a field that's focused or has an error, in points */
const HALO_WIDTH = 2;

/**
 * SwiftUI's text field in a box like the web app's input, with its label above, and its error or hint
 * under it. Android has its own file.
 */
export function TextField({label, purpose, error, hint, onBlur, ref, ...input}: TextFieldProps) {
  const [foreground, placeholder, page, border, ring, focusRing, errorBorder, errorRing] =
    useCSSVariable([
      '--color-foreground',
      '--color-subtle-foreground',
      '--color-background',
      '--color-input',
      '--color-ring',
      '--color-focus-ring',
      '--color-destructive-border',
      '--color-destructive-ring',
    ]);
  const cornerRadius = Number(useCSSVariable('--radius-control'));
  const [isFocused, setIsFocused] = useState(false);
  const field = useRef<TextInputRef>(null);
  const focus = () => {
    field.current?.focus();
  };
  useImperativeHandle(ref, () => ({focus}));

  // The focus shows over the error, as on web
  let boxBorder = border;
  let halo: typeof border = 'transparent';
  if (isFocused) {
    boxBorder = ring;
    halo = focusRing;
  } else if (error !== undefined) {
    boxBorder = errorBorder;
    halo = errorRing;
  }

  return (
    // Without `width: '100%'`, which would shrink the field to its text in @expo/ui's `ScrollView`.
    // TODO: remove this comment with Expo SDK 59, which fixes it: https://github.com/expo/expo/pull/46549
    <Column spacing={6}>
      <Text
        textStyle={{color: String(foreground), fontSize: 15, fontWeight: '500'}}
        modifiers={[font({textStyle: 'subheadline', weight: 'medium'})]}
      >
        {label}
      </Text>
      <TextInput
        ref={field}
        accessibilityLabel={label}
        textStyle={{color: String(foreground)}}
        placeholderTextColor={String(placeholder)}
        modifiers={[
          padding({horizontal: 16, vertical: 8}),
          // The smallest a finger can tap, and taller with larger text
          frame({minHeight: 44}),
          background(String(page), shapes.roundedRectangle({cornerRadius})),
          strokeBorder({content: String(boxBorder), shape: 'roundedRectangle', cornerRadius}),
          // The halo, behind the box and past its edges, without taking room
          padding({all: HALO_WIDTH}),
          background(
            String(halo),
            shapes.roundedRectangle({cornerRadius: cornerRadius + HALO_WIDTH}),
          ),
          padding({all: -HALO_WIDTH}),
          // SwiftUI's field only takes the taps on its line of text
          contentShape(shapes.rectangle()),
          onTapGesture(focus),
        ]}
        onFocus={() => {
          setIsFocused(true);
        }}
        onBlur={() => {
          setIsFocused(false);
          onBlur?.();
        }}
        {...TEXT_FIELD_PROPS[purpose]}
        {...input}
      />
      <Feedback error={error} hint={hint} />
    </Column>
  );
}
