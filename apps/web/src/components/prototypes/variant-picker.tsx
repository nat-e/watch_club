import {Radio} from '@base-ui/react/radio';
import {RadioGroup} from '@base-ui/react/radio-group';
import {getRouteApi} from '@tanstack/react-router';
import {cn} from 'cn';
import {useId} from 'react';
import {toggleVariants} from '@/components/ui/toggle';

/**
 * One part of a prototype's page that varies, such as its layout or its sample data, and the
 * options it switches between. The URL holds the selected option, so switching one axis keeps the
 * others.
 */
interface Axis<Value extends string = string> {
  /** The URL parameter that holds the selected option, such as `layout` */
  param: string;
  /** Its name in the prototype's controls, such as "Layout" */
  label: string;
  /** Its options, of which the first is selected until another is picked */
  options: Array<VariantOption<Value>>;
}

/** An option of an axis. */
interface VariantOption<Value extends string> {
  /** The option in the URL, such as `cards` */
  value: Value;
  /** Its name in the prototype's controls, such as "Cards" */
  label: string;
  /** Its main idea in one line, which the controls show while it's selected */
  pitch?: string;
}

/** The route of the prototypes' pages, whose URL holds the axes' options. */
const PROTOTYPE_PAGE_ROUTE = getRouteApi('/_dev/dev/prototypes/$prototype/$');

/** Returns `axis`, typed so that `useVariant` returns one of its options' values. */
export function defineAxis<Value extends string>(axis: Axis<Value>): Axis<Value> {
  return axis;
}

/** Returns the value of the axis's selected option. */
export function useVariant<Value extends string>(axis: Axis<Value>): Value {
  const selected = PROTOTYPE_PAGE_ROUTE.useSearch()[axis.param];
  const option = axis.options.find(each => each.value === selected) ?? axis.options[0];
  if (!option) {
    throw new Error(`the axis ${axis.param} needs options`);
  }
  return option.value;
}

/**
 * The options of an axis, in a prototype's controls, with the selected option's pitch below. Picking
 * one shows it on the page.
 */
export function VariantPicker({axis}: {axis: Axis}) {
  const selected = useVariant(axis);
  const navigate = PROTOTYPE_PAGE_ROUTE.useNavigate();
  const labelId = useId();
  const pitch = axis.options.find(option => option.value === selected)?.pitch;

  return (
    <section aria-labelledby={labelId} className="flex min-w-0 flex-col gap-2">
      <h3 id={labelId} className="text-sm font-semibold">
        {axis.label}
      </h3>
      <RadioGroup
        aria-labelledby={labelId}
        value={selected}
        onValueChange={value => {
          // In place of the current option, and where the page was scrolled to, to compare them
          void navigate({
            search: previous => ({...previous, [axis.param]: value}),
            replace: true,
            resetScroll: false,
          });
        }}
        className="flex flex-wrap gap-1"
      >
        {axis.options.map(option => (
          <Radio.Root
            key={option.value}
            value={option.value}
            // `cn` lets the pill's classes replace the toggle's defaults
            className={cn(toggleVariants({variant: 'pill', size: 'sm'}))}
          >
            {option.label}
          </Radio.Root>
        ))}
      </RadioGroup>
      {pitch && <p className="text-sm text-muted-foreground">{pitch}</p>}
    </section>
  );
}
