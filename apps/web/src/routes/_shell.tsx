import {createFileRoute, Outlet} from '@tanstack/react-router';
import {AppShell} from '@/components/layouts/app-shell';
import {requireSignIn} from '@/lib/require-sign-in';

/**
 * The layout of the pages for signed-in Users, beside a sidebar with the navigation and their menu.
 * On phones, the sidebar slides in from each page's bar.
 */
export const Route = createFileRoute('/_shell')({
  // For the pages below that only some Users may open
  beforeLoad: async ({context, location}) => ({
    user: await requireSignIn(context.queryClient, location),
  }),
  component: () => (
    <AppShell>
      <Outlet />
    </AppShell>
  ),
});
