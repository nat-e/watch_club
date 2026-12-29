/** The content of a text field, which decides how the device helps to enter it. */
export type TextFieldPurpose =
  | AutofillPurpose
  /** An address that isn't the User's own, such as their Kindle's */
  | 'email'
  | 'text';

/** The content that the device's autofill offers: only what signs the User in. */
type AutofillPurpose = 'url' | 'username' | 'current-password' | 'new-password';

/** The props of a text field that depend on its purpose, as iOS takes them. */
interface PurposeProps {
  autoComplete: AutofillPurpose | 'off';
  inputMode: 'url' | 'email' | 'text';
  secureTextEntry: boolean;
  autoCapitalize: 'none' | 'sentences';
  autoCorrect: boolean;
}

/** The props of a field whose content must stay as it's typed */
const VERBATIM_PROPS = {
  inputMode: 'text',
  secureTextEntry: false,
  autoCapitalize: 'none',
  autoCorrect: false,
} as const;

/** The autofill, keyboard, masking, capitals and correction of the fields with each purpose */
export const TEXT_FIELD_PROPS: Record<TextFieldPurpose, PurposeProps> = {
  url: {...VERBATIM_PROPS, autoComplete: 'url', inputMode: 'url'},
  username: {...VERBATIM_PROPS, autoComplete: 'username'},
  'current-password': {
    ...VERBATIM_PROPS,
    autoComplete: 'current-password',
    secureTextEntry: true,
  },
  'new-password': {...VERBATIM_PROPS, autoComplete: 'new-password', secureTextEntry: true},
  email: {...VERBATIM_PROPS, autoComplete: 'off', inputMode: 'email'},
  text: {
    autoComplete: 'off',
    inputMode: 'text',
    secureTextEntry: false,
    autoCapitalize: 'sentences',
    autoCorrect: true,
  },
};
