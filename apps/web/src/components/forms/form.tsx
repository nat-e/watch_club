/**
 * The web app's forms, built with TanStack Form, with the same components as the mobile app's.
 */
import {
  createFormHook,
  type FieldWithValue,
  getFormHookHelpers,
  useSelector,
} from '@tanstack/react-form';
import type {ComponentProps, ReactNode} from 'react';
import {TextField} from '@/components/forms/text-field';
import {Button} from '@/components/ui/button';
import {FieldError} from '@/components/ui/field';

const {fieldComponent} = getFormHookHelpers();

/** A form's field in a text field, with the first of its errors, if any. */
function FormTextField({
  field,
  ...textField
}: {field: FieldWithValue<string>} & Omit<
  ComponentProps<typeof TextField>,
  'name' | 'value' | 'onChange' | 'onBlur' | 'error'
>) {
  return (
    <TextField
      {...textField}
      name={field.name}
      value={field.value}
      onChange={event => {
        field.handleChange(event.target.value);
      }}
      onBlur={field.handleBlur}
      error={field.errors[0]?.message}
    />
  );
}

/** The `<form>` around the fields, which submits through TanStack Form rather than the browser. */
function Form(props: Omit<ComponentProps<'form'>, 'onSubmit' | 'noValidate'>) {
  const form = useFormContext();
  return (
    <form
      {...props}
      // The fields show the form's errors rather than the browser's
      noValidate
      onSubmit={event => {
        event.preventDefault();
        void form.handleSubmit();
      }}
    />
  );
}

/** The form's errors that belong to no field, such as when the server is down. */
function FormError() {
  const form = useFormContext();
  return (
    <form.Subscribe selector={state => state.errors}>
      {errors => <FieldError errors={errors} />}
    </form.Subscribe>
  );
}

/**
 * The button that submits the form, disabled while the form submits, when it shows `pending` instead
 * of its label if given.
 */
function SubmitButton({
  pending,
  requiresChange = false,
  children,
  ...props
}: {
  pending?: ReactNode;
  /**
   * Whether the button is also disabled while the form's values are its default ones, for a form
   * that edits something that exists
   */
  requiresChange?: boolean;
} & Omit<ComponentProps<typeof Button>, 'type' | 'disabled'>) {
  const form = useFormContext();
  const isSubmitting = useSelector(form.atom, state => state.isSubmitting);
  // Read only when required, as it compares every value deeply
  const lacksRequiredChange = useSelector(
    form.atom,
    state => requiresChange && state.isDefaultValue,
  );
  return (
    <Button {...props} type="submit" disabled={isSubmitting || lacksRequiredChange}>
      {isSubmitting && pending !== undefined ? pending : children}
    </Button>
  );
}

// biome-ignore-start lint/style/useNamingConvention: the keys name components, as `<form.Form>`
const formHook = createFormHook({
  fieldComponents: {TextField: fieldComponent.strict(FormTextField, 'field')},
  formComponents: {Form, FormError, SubmitButton},
});
// biome-ignore-end lint/style/useNamingConvention: the keys name components

const {useFormContext} = formHook;

/**
 * Returns the form for the options, which draws its fields and buttons with this app's components:
 * `<form.Form>`, `<field.TextField>`, `<form.FormError>` and `<form.SubmitButton>`.
 */
export const useAppForm = formHook.useAppForm;
