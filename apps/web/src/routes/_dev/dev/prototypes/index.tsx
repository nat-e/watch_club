import {createFileRoute, Link} from '@tanstack/react-router';
import {FlaskConicalIcon} from 'lucide-react';
import {AppShell} from '@/components/layouts/app-shell';
import {Page} from '@/components/layouts/page';
import {listPrototypes, type Prototype} from '@/components/prototypes/prototype-files';
import {Badge} from '@/components/ui/badge';
import {Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle} from '@/components/ui/empty';

/** The list of this worktree's prototypes, each a few designs of a page to compare. */
export const Route = createFileRoute('/_dev/dev/prototypes/')({
  // A production build drops the page's code, see `_dev.tsx`
  component: import.meta.env.DEV ? Prototypes : undefined,
});

function Prototypes() {
  const prototypes = listPrototypes();
  return (
    <AppShell>
      <Page title="Prototypes">
        <p className="max-w-readable leading-7 text-muted-foreground">
          Designs to compare before building them, each on a page of the app with sample data.
          Create one with{' '}
          <code className="font-mono text-foreground">pnpm prototype &lt;name&gt;</code>.
        </p>
        {prototypes.length === 0 ? (
          <Empty className="border">
            <EmptyHeader>
              <EmptyMedia variant="icon">
                <FlaskConicalIcon />
              </EmptyMedia>
              <EmptyTitle>No prototypes yet</EmptyTitle>
              <EmptyDescription>
                Create one to compare a few designs without changing the app.
              </EmptyDescription>
            </EmptyHeader>
          </Empty>
        ) : (
          <ul className="flex flex-col gap-3">
            {prototypes.map(prototype => (
              <PrototypeCard key={prototype.folder} prototype={prototype} />
            ))}
          </ul>
        )}
      </Page>
    </AppShell>
  );
}

/**
 * A prototype in the list: its name, which opens its first page, its level and description, links
 * to its other pages, and its folder.
 */
function PrototypeCard({prototype}: {prototype: Prototype}) {
  const otherPages = prototype.pages.filter(page => page !== '');
  return (
    <li className="relative flex flex-col gap-2 rounded-lg border bg-card p-4 transition-colors hover:bg-accent">
      <div className="flex flex-wrap items-center gap-2">
        <h2 className="font-semibold">
          <Link
            to="/dev/prototypes/$prototype/$"
            params={{prototype: prototype.folder, _splat: ''}}
            // The whole card opens it
            className="rounded-sm outline-none after:absolute after:inset-0 after:rounded-lg focus-visible:after:ring-3 focus-visible:after:ring-ring/50"
          >
            {prototype.name}
          </Link>
        </h2>
        {prototype.level && (
          <Badge variant="secondary" className="capitalize">
            {prototype.level}
          </Badge>
        )}
      </div>
      {prototype.description && (
        <p className="max-w-readable text-muted-foreground">{prototype.description}</p>
      )}
      {otherPages.length > 0 && (
        // Above the link that covers the card
        <nav aria-label={`Pages of ${prototype.name}`} className="relative flex flex-wrap gap-x-4">
          {otherPages.map(page => (
            <Link
              key={page}
              to="/dev/prototypes/$prototype/$"
              params={{prototype: prototype.folder, _splat: page}}
              className="font-mono text-sm text-primary underline-offset-4 hover:underline"
            >
              /{page}
            </Link>
          ))}
        </nav>
      )}
      <p className="font-mono text-xs text-muted-foreground">
        apps/web/prototypes/{prototype.folder}
      </p>
      {prototype.error && <p className="text-sm text-destructive">{prototype.error}</p>}
    </li>
  );
}
