import {mergeProps} from '@base-ui/react/merge-props';
import {useRender} from '@base-ui/react/use-render';
import type {ReactNode} from 'react';

/**
 * A quiet action beside a Content's main one: its icon in a circle, with its label under it. A
 * button, unless `render` makes it another element, such as a link. A disabled one dims its icon
 * and label, and keeps its circle solid so that the backdrop doesn't show through.
 */
export function RoundAction({
  label,
  icon,
  render,
  ref,
  ...props
}: useRender.ComponentProps<'button'> & {label: string; icon: ReactNode}) {
  return useRender({
    defaultTagName: 'button',
    render,
    ref,
    props: mergeProps<'button'>(
      {
        className:
          'group/action flex w-28 flex-col items-center gap-tight rounded-control text-xs text-muted-foreground aria-busy:cursor-progress disabled:pointer-events-none disabled:text-disabled-foreground',
        children: (
          <>
            <span className="grid size-control-lg place-items-center rounded-full border border-border bg-secondary text-foreground transition-colors group-disabled/action:text-disabled-foreground group-hover/action:bg-accent group-active/action:bg-pressed [&_svg]:size-icon">
              {icon}
            </span>
            {/* On one line, so that a label that changes doesn't move what's under it */}
            <span className="whitespace-nowrap">{label}</span>
          </>
        ),
      },
      props,
    ),
  });
}
