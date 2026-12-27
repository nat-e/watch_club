import {useId} from 'react';
import {Checkbox} from '@/components/ui/checkbox';
import {Field, FieldContent, FieldDescription, FieldLabel, FieldTitle} from '@/components/ui/field';

/**
 * A checkbox that turns a setting on or off, on a card with its label and a hint about what it does. A
 * click anywhere on the card toggles it.
 */
export function CheckboxField({
  label,
  description,
  value,
  onChange,
}: {
  label: string;
  description: string;
  value: boolean;
  onChange: (value: boolean) => void;
}) {
  const id = useId();
  const labelId = useId();
  const descriptionId = useId();
  return (
    <FieldLabel htmlFor={id}>
      <Field orientation="horizontal">
        {/* Named after its label only, rather than after all the card's text */}
        <Checkbox
          id={id}
          aria-labelledby={labelId}
          aria-describedby={descriptionId}
          checked={value}
          onCheckedChange={isChecked => {
            onChange(isChecked);
          }}
        />
        <FieldContent>
          <FieldTitle id={labelId}>{label}</FieldTitle>
          <FieldDescription id={descriptionId}>{description}</FieldDescription>
        </FieldContent>
      </Field>
    </FieldLabel>
  );
}
