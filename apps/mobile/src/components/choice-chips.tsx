import {Chip, type ChipVariant} from '@/components/chip';
import {ScrollRow} from '@/components/scroll-row';

/** The options of `ChoiceChips`, and the one picked. */
interface ChoiceChipsProps<Value extends string | null> {
  /** The purpose of the options, which screen readers announce */
  label: string;
  options: ReadonlyArray<{value: Value; label: string}>;
  value: Value;
  /** Picks another option than `value` */
  onChange: (value: Value) => void;
  /**
   * `chip` for filters, such as a search's scopes, and `pill` for views, such as a TV Show's
   * seasons
   */
  variant?: ChipVariant;
}

/** A row of chips of which one is picked. It scrolls sideways when they don't fit. */
export function ChoiceChips<Value extends string | null>({
  label,
  options,
  value,
  onChange,
  variant,
}: ChoiceChipsProps<Value>) {
  return (
    <ScrollRow
      accessibilityRole="radiogroup"
      accessibilityLabel={label}
      contentContainerClassName="gap-2 px-4 py-2"
    >
      {options.map(option => (
        <Chip
          key={option.value}
          role="radio"
          label={option.label}
          isOn={option.value === value}
          onPress={() => {
            if (option.value !== value) {
              onChange(option.value);
            }
          }}
          variant={variant}
        />
      ))}
    </ScrollRow>
  );
}
