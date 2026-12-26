import {cn} from 'cn';
import type {ReactNode} from 'react';
import {SidebarTrigger} from '@/components/ui/sidebar';

/** The bar of a page, which stays at its top: its title and its `actions`. */
export function PageBar({
  title,
  actions,
  leading = <SidebarTrigger className="md:hidden" />,
  className,
}: {
  title: string;
  /** The controls at the end of the bar */
  actions?: ReactNode;
  /** The button before the title: on phones, it slides the sidebar in, unless it's another one */
  leading?: ReactNode;
  className?: string;
}) {
  return (
    <header
      className={cn(
        'sticky top-0 z-10 flex h-16 shrink-0 items-center gap-2 border-b bg-background px-page',
        className,
      )}
    >
      {leading}
      <h1 className="truncate text-base font-semibold max-md:mr-auto max-md:not-last:shrink-0 md:flex-1">
        {title}
      </h1>
      {actions}
    </header>
  );
}

/**
 * A page for signed-in Users: a bar with its title and its `actions`, such as the search field, then
 * its content. On phones, the bar's button slides the sidebar in.
 */
export function Page({
  title,
  actions,
  toolbar,
  width = 'panel',
  children,
}: {
  title: string;
  /** The controls at the end of the bar */
  actions?: ReactNode;
  /** The controls of what the page shows, in the first row of its column, close to the bar */
  toolbar?: ReactNode;
  /**
   * `panel`: a centered column, for forms and lists. `full`: the whole width, for a grid of posters,
   * such as Browse's
   */
  width?: 'panel' | 'full';
  children?: ReactNode;
}) {
  return (
    <>
      <PageBar title={title} actions={actions} />
      {/* One column, so a long line of text can't widen the page past the screen */}
      <div
        className={cn(
          'mx-auto grid w-full flex-1 grid-cols-1 content-start gap-6 px-page py-page-y',
          toolbar && 'pt-group',
          width === 'panel' && 'max-w-panel',
        )}
      >
        {toolbar}
        {children}
      </div>
    </>
  );
}
