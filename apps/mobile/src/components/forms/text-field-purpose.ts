/**
 * What a text field holds, from which it sets its keyboard, autofill and masking. None of them is
 * capitalized or corrected.
 */
export type TextFieldPurpose =
  | 'url'
  | 'username'
  | 'current-password'
  | 'new-password'
  /** An address that isn't the User's own, such as their Kindle's */
  | 'email'
  | 'text';

/**
 * Returns what the device's autofill fills the field with, or null when it leaves it alone: only what
 * signs the User in.
 */
export function autofillHint(
  purpose: TextFieldPurpose,
): Exclude<TextFieldPurpose, 'email' | 'text'> | null {
  switch (purpose) {
    case 'url':
    case 'username':
    case 'current-password':
    case 'new-password':
      return purpose;
    case 'email':
    case 'text':
      return null;
  }
}
