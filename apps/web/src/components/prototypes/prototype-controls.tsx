import {Popover} from '@base-ui/react/popover';
import {getRouteApi, Link} from '@tanstack/react-router';
import {FlaskConicalIcon} from 'lucide-react';
import type {ReactNode} from 'react';
import {findPrototype} from '@/components/prototypes/prototype-files';
import {Button, buttonVariants} from '@/components/ui/button';

/** The route of the prototypes' pages. */
const PROTOTYPE_PAGE_ROUTE = getRouteApi('/_dev/dev/prototypes/$prototype/$');

/**
 * The controls of a prototype's page: a flask button, and the panel it opens under it, with the
 * prototype's name, a link to every prototype, then `children`, such as its `VariantPicker`s. The
 * page places it in its top bar, such as in `Page`'s `actions`, where the button sits at the end.
 * Closed when the page opens, so the page looks as it would ship.
 */
export function PrototypeControls({children}: {children: ReactNode}) {
  const {prototype: folder} = PROTOTYPE_PAGE_ROUTE.useParams();
  const name = findPrototype(folder)?.name ?? folder;

  return (
    <Popover.Root>
      <Popover.Trigger
        render={
          <Button
            variant="secondary"
            size="icon-sm"
            aria-label="Prototype controls"
            title={name}
            // At the end, even where the bar's title doesn't take the room before it, as on phones
            className="ml-auto rounded-full"
          />
        }
      >
        <FlaskConicalIcon />
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner
          side="bottom"
          align="end"
          sideOffset={8}
          collisionPadding={16}
          className="isolate z-50"
        >
          <Popover.Popup className="flex max-h-[min(60svh,var(--available-height))] w-[min(24rem,var(--available-width))] flex-col overflow-hidden rounded-xl border bg-popover text-popover-foreground shadow-lg outline-none">
            <header className="flex items-center gap-2 border-b py-2 pr-2 pl-4">
              <Popover.Title className="min-w-0 flex-1 truncate text-sm font-semibold">
                {name}
              </Popover.Title>
              <Link to="/dev/prototypes" className={buttonVariants({variant: 'ghost', size: 'sm'})}>
                All prototypes
              </Link>
            </header>
            <div className="flex min-h-0 flex-col gap-4 overflow-y-auto p-4">{children}</div>
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}
