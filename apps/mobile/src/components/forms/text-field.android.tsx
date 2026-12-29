import {OutlinedTextField, Text, type TextFieldRef, useNativeState} from '@expo/ui/jetpack-compose';
import {fillMaxWidth, semantics} from '@expo/ui/jetpack-compose/modifiers';
import {useImperativeHandle, useRef} from 'react';
import type {TextFieldProps} from '@/components/forms/text-field';
import {TEXT_FIELD_PROPS} from '@/components/forms/text-field-purpose';
import {useAnnouncement} from '@/components/text';

/** Android's keyboards, by the input mode that asks for each */
const KEYBOARD_TYPES = {url: 'uri', email: 'email', text: 'text'} as const;

/**
 * A text field as Material 3 draws one: outlined, with its label inside, and its error or hint
 * under it.
 */
export function TextField({
  label,
  purpose,
  error,
  hint,
  defaultValue = '',
  onChangeText,
  onBlur,
  placeholder,
  autoFocus,
  returnKeyType,
  onSubmitEditing,
  ref,
}: TextFieldProps) {
  const value = useNativeState(defaultValue);
  const field = useRef<TextFieldRef>(null);
  useImperativeHandle(ref, () => ({
    focus: () => {
      void field.current?.focus();
    },
  }));
  // Material shows the error itself, rather than through `Feedback`, which announces it elsewhere
  useAnnouncement(error);

  const {autoComplete, inputMode, secureTextEntry, autoCapitalize, autoCorrect} =
    TEXT_FIELD_PROPS[purpose];
  const supportingText = error ?? hint;
  return (
    <OutlinedTextField
      ref={field}
      value={value}
      singleLine
      autoFocus={autoFocus}
      isError={error !== undefined}
      visualTransformation={secureTextEntry ? 'password' : 'none'}
      keyboardOptions={{
        keyboardType: secureTextEntry ? 'password' : KEYBOARD_TYPES[inputMode],
        capitalization: autoCapitalize,
        autoCorrectEnabled: autoCorrect,
        imeAction: returnKeyType,
      }}
      keyboardActions={{onNext: onSubmitEditing, onGo: onSubmitEditing}}
      onValueChange={onChangeText}
      onFocusChanged={focused => {
        if (!focused) {
          onBlur?.();
        }
      }}
      modifiers={[
        fillMaxWidth(),
        // Autofill finds the field by its content type
        ...(autoComplete === 'off' ? [] : [semantics({contentType: autoComplete})]),
      ]}
    >
      <OutlinedTextField.Label>
        <Text>{label}</Text>
      </OutlinedTextField.Label>
      {placeholder !== undefined && (
        <OutlinedTextField.Placeholder>
          <Text>{placeholder}</Text>
        </OutlinedTextField.Placeholder>
      )}
      {supportingText !== undefined && (
        <OutlinedTextField.SupportingText>
          <Text>{supportingText}</Text>
        </OutlinedTextField.SupportingText>
      )}
    </OutlinedTextField>
  );
}
