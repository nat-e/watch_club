/**
 * The list beside the item it opens, as the Inbox and Playlists show them, with the first item open
 * until the User picks another.
 */
import {useNavigate} from '@tanstack/react-router';
import {cn} from 'cn';
import {type ReactNode, useEffect, useEffectEvent, useRef} from 'react';
import type {FileRouteTypes} from '@/routeTree.gen';

/**
 * A page's list beside the item it opens, under the page's bar: where the page is wide enough, both
 * show and the list scrolls on its own; narrower pages show the list, or the open item in its place.
 * The open item scrolls itself.
 *
 * Its container is named `split-view`: the bar, the list and the item style themselves by the
 * page's width with its variants, such as `@4xl/split-view:hidden` for a link back to the list,
 * which only shows where the list isn't beside the item.
 */
export function SplitView({
  bar,
  list,
  listLabel,
  isOpen,
  detail,
}: {
  /** The page's bar, above the list and the item */
  bar: ReactNode;
  /** The items, which open beside it */
  list: ReactNode;
  /** The list's name, for screen readers */
  listLabel: string;
  /** Whether an item is open, which shows in the list's place on narrower pages */
  isOpen: boolean;
  /** The open item, or `OpenFirstItem` while none is */
  detail: ReactNode;
}) {
  return (
    <div className="@container/split-view flex h-[calc(100svh-var(--tv-bar-height))] flex-col">
      {bar}
      <div className="flex min-h-0 flex-1">
        <nav
          aria-label={listLabel}
          className={cn(
            'w-full flex-col overflow-y-auto [scrollbar-color:var(--color-accent)_transparent] [scrollbar-width:thin] @4xl/split-view:flex @4xl/split-view:w-96 @4xl/split-view:shrink-0 @4xl/split-view:border-r @4xl/split-view:border-border-subtle',
            isOpen ? 'hidden' : 'flex',
          )}
        >
          {list}
        </nav>
        <div
          className={cn('min-w-0 flex-1 flex-col @4xl/split-view:flex', isOpen ? 'flex' : 'hidden')}
        >
          {detail}
        </div>
      </div>
    </div>
  );
}

/** A route that opens an item of a list by its ID, such as `/inbox/$id`. */
type ItemRoute = Extract<FileRouteTypes['to'], `${string}/$id`>;

/**
 * The item's place in `SplitView` while the User hasn't picked one. Where it shows beside the list,
 * it opens the first item, in place of the list's address; elsewhere, the list shows alone.
 */
export function OpenFirstItem({
  itemRoute,
  firstItemId,
  search,
}: {
  itemRoute: ItemRoute;
  /** The first item's ID, once the list has one */
  firstItemId?: string;
  /** The parameters of the list's address to keep, such as which of its items it shows */
  search?: {archived?: boolean};
}) {
  const navigate = useNavigate();
  // Takes no space: it only tells whether the item's place shows
  const place = useRef<HTMLDivElement>(null);
  const openItem = useEffectEvent((itemId: string) => {
    void navigate({to: itemRoute, params: {id: itemId}, search, replace: true});
  });

  useEffect(() => {
    const isBesideList = place.current !== null && place.current.offsetParent !== null;
    if (firstItemId !== undefined && isBesideList) {
      openItem(firstItemId);
    }
  }, [firstItemId]);

  return <div ref={place} />;
}
