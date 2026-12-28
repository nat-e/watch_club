import {OutlinedTextField, Text, type TextFieldRef, useNativeState} from '@expo/ui/jetpack-compose';
import {fillMaxWidth, semantics} from '@expo/ui/jetpack-compose/modifiers';
import {useImperativeHandle, useRef} from 'react';
import type {TextFieldProps} from '@/components/forms/text-field';
import {autofillHint, type TextFieldPurpose} from '@/components/forms/text-field-purpose';
import {useAnnouncement} from '@/components/text';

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

  const isPassword = purpose === 'current-password' || purpose === 'new-password';
  const autofilled = autofillHint(purpose);
  const supportingText = error ?? hint;
  return (
    <OutlinedTextField
      ref={field}
      value={value}
      singleLine
      autoFocus={autoFocus}
      isError={error !== undefined}
      visualTransformation={isPassword ? 'password' : 'none'}
      keyboardOptions={{
        keyboardType: keyboardType(purpose),
        capitalization: 'none',
        autoCorrectEnabled: false,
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
        ...(autofilled === null ? [] : [semantics({contentType: autofilled})]),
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

/** Returns Android's keyboard for a field with this purpose. */
function keyboardType(purpose: TextFieldPurpose) {
  switch (purpose) {
    case 'url':
      return 'uri';
    case 'current-password':
    case 'new-password':
      return 'password';
    case 'email':
      return 'email';
    case 'username':
    case 'text':
      return 'text';
  }
}
