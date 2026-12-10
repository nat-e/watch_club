// biome-ignore-all lint/style/useFilenamingConvention: TanStack Router names a route that takes the rest of the path `$`
import {createFileRoute, type ErrorComponentProps, Link, useRouter} from '@tanstack/react-router';
import {AppShell} from '@/components/layouts/app-shell';
import {Page} from '@/components/layouts/page';
import {loadPrototypePage} from '@/components/prototypes/prototype-files';
import {Button, buttonVariants} from '@/components/ui/button';

/**
 * A prototype's page, from its folder in `apps/web/prototypes`: its `index.tsx` at the prototype's
 * own address, and its `x.tsx` at `/x` after it. When the page fails, this shows why instead.
 */
export const Route = createFileRoute('/_dev/dev/prototypes/$prototype/$')({
  // Any parameters, as each axis of the prototype's variants has its own
  validateSearch: (search: Record<string, unknown>) => search,
  // A production build drops the code below, see `_dev.tsx`
  loader: import.meta.env.DEV
    ? async ({params}) => ({
        page: await loadPrototypePage(params.prototype, params._splat ?? ''),
      })
    : undefined,
  component: import.meta.env.DEV ? PrototypePage : undefined,
  errorComponent: import.meta.env.DEV ? PrototypeError : undefined,
});

function PrototypePage() {
  const {page: LoadedPage} = Route.useLoaderData();
  return <LoadedPage />;
}

/** The page in place of a prototype's page that failed, with why, so its author can fix it. */
function PrototypeError({error}: ErrorComponentProps) {
  const router = useRouter();
  return (
    <AppShell>
      <Page
        title="This prototype needs fixing"
        actions={
          <Link to="/dev/prototypes" className={buttonVariants({variant: 'ghost', size: 'sm'})}>
            All prototypes
          </Link>
        }
      >
        <p className="max-w-readable leading-7 text-muted-foreground">
          The app is running. Fix the prototype's files, then try again.
        </p>
        <pre className="overflow-auto rounded-lg border bg-card p-4 font-mono text-xs text-muted-foreground">
          {error instanceof Error ? (error.stack ?? error.message) : String(error)}
        </pre>
        <Button
          variant="secondary"
          className="w-fit"
          onClick={() => {
            void router.invalidate();
          }}
        >
          Try again
        </Button>
      </Page>
    </AppShell>
  );
}
