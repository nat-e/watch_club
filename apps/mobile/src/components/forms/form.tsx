/**
 * The mobile app's forms, built with TanStack Form, whose fields and buttons the platform draws.
 */
import {Button, Text} from '@expo/ui';
import {fillMaxWidth} from '@expo/ui/jetpack-compose/modifiers';
import {controlSize, font, foregroundStyle, frame} from '@expo/ui/swift-ui/modifiers';
import {
  createFormHook,
  type FieldWithValue,
  getFormHookHelpers,
  useSelector,
} from '@tanstack/react-form';
import type {ReactNode} from 'react';
import {useCSSVariable} from 'uniwind';
import {TextField, type TextFieldProps} from '@/components/forms/text-field';
import {EditScreen} from '@/components/layouts/edit-screen';
import {Feedback} from '@/components/text';

const {fieldComponent} = getFormHookHelpers();

/** A form's field in a text field, with the first of its errors, or else the hint. */
function FormTextField({
  field,
  ...textField
}: {field: FieldWithValue<string>} & Omit<
  TextFieldProps,
  'error' | 'defaultValue' | 'onChangeText' | 'onBlur'
>) {
  return (
    <TextField
      {...textField}
      error={field.errors[0]?.message}
      defaultValue={field.value}
      onChangeText={text => {
        field.handleChange(text);
      }}
      onBlur={field.handleBlur}
    />
  );
}

/** The form's errors that belong to no field, such as when the server is down, or else the hint. */
function FormFeedback({hint}: {hint?: string}) {
  const form = useFormContext();
  return (
    <form.Subscribe selector={state => state.errors}>
      {errors => <Feedback error={errors[0]?.message} hint={hint} />}
    </form.Subscribe>
  );
}

/** The button that submits the form, large and as wide as the form, and disabled meanwhile. */
function SubmitButton({children}: {children: string}) {
  const form = useFormContext();
  const isSubmitting = useSelector(form.atom, state => state.isSubmitting);
  const primaryForeground = String(useCSSVariable('--color-primary-foreground'));
  return (
    <Button
      variant="filled"
      disabled={isSubmitting}
      onPress={() => {
        void form.handleSubmit();
      }}
      // Each platform reads its own modifiers
      modifiers={[fillMaxWidth(), controlSize('large')]}
    >
      <Text
        // Only iOS reads these: Android already writes in its own color and weight
        modifiers={[
          font({textStyle: 'body', weight: 'semibold'}),
          // iOS would write in white on the pink. Disabled, the platform's own faded color
          ...(isSubmitting ? [] : [foregroundStyle(primaryForeground)]),
          // SwiftUI sizes a button to its label, so the label takes the whole width
          frame({maxWidth: Number.POSITIVE_INFINITY}),
        ]}
      >
        {children}
      </Text>
    </Button>
  );
}

/**
 * An `EditScreen` whose Done submits the form: the sheet closes once the form is submitted, and
 * stays open on the errors the form shows.
 */
function FormEditScreen({
  saveLabel,
  requiresChange = false,
  children,
}: {
  /** The label of the button that submits, when it does more than save, such as Recommend */
  saveLabel?: string;
  /**
   * Whether the button is also disabled while the form's values are its default ones, for a form
   * that edits something that exists
   */
  requiresChange?: boolean;
  /** Returns the `FieldGroup.Section`s that edit the form, given whether it's submitting */
  children: (isSubmitting: boolean) => ReactNode;
}) {
  const form = useFormContext();
  const isSubmitting = useSelector(form.atom, state => state.isSubmitting);
  // Read only when required, as it compares every value deeply
  const lacksRequiredChange = useSelector(
    form.atom,
    state => requiresChange && state.isDefaultValue,
  );
  return (
    <EditScreen
      saveLabel={saveLabel}
      save={async () => {
        await form.handleSubmit();
        // Rejects so that the sheet stays open: the form shows why it wasn't submitted
        if (!form.state.isSubmitSuccessful) {
          throw new Error("the form wasn't submitted");
        }
      }}
      canSave={!isSubmitting && !lacksRequiredChange}
    >
      {children(isSubmitting)}
    </EditScreen>
  );
}

// biome-ignore-start lint/style/useNamingConvention: the keys name components, as `<form.SubmitButton>`
const formHook = createFormHook({
  fieldComponents: {TextField: fieldComponent.strict(FormTextField, 'field')},
  formComponents: {EditScreen: FormEditScreen, FormFeedback, SubmitButton},
});
// biome-ignore-end lint/style/useNamingConvention: the keys name components

const {useFormContext} = formHook;

/**
 * Returns the form for the options, which draws its fields and buttons with this app's
 * components: `<field.TextField>`, `<form.SubmitButton>`, `<form.FormFeedback>`, and
 * `<form.EditScreen>` for a form in a sheet. Form components go inside `<form.AppForm>`.
 */
export const useAppForm = formHook.useAppForm;
