/**
 * Replace this with the task this screen helps someone do. Once a round ends, add what was picked,
 * and what was rejected and why.
 *
 * `pnpm prototype <name>` copies this file to `apps/web/prototypes/<name>/index.tsx`.
 */
import {cn} from 'cn';
import {AppShell} from '@/components/layouts/app-shell';
import {Page} from '@/components/layouts/page';
import {PrototypeControls} from '@/components/prototypes/prototype-controls';
import {defineAxis, useVariant, VariantPicker} from '@/components/prototypes/variant-picker';

const LAYOUT = defineAxis({
  param: 'layout',
  label: 'Layout',
  options: [
    {value: 'rows', label: 'Rows', pitch: 'One item per row, with room for its details.'},
    {value: 'cards', label: 'Cards', pitch: 'A visual overview, with one card per item.'},
    {value: 'compact', label: 'Compact', pitch: 'A dense list, to scan many items.'},
  ],
});

/** The sample data, as an axis too, to show every state the design must handle. */
const DATA = defineAxis({
  param: 'data',
  label: 'Sample data',
  options: [
    {value: 'full', label: 'Full'},
    {value: 'empty', label: 'Empty'},
    {value: 'long', label: 'Long titles'},
  ],
});

/** The titles of each option of `DATA`. */
const TITLES = {
  full: ['Alien', 'Arrival', 'Blade Runner 2049', 'Dune: Part Two', 'Heat', 'Paddington 2'],
  empty: [],
  long: [
    'The Lord of the Rings: The Fellowship of the Ring',
    'Borat: Cultural Learnings of America for Make Benefit Glorious Nation of Kazakhstan',
    'Dr. Strangelove or: How I Learned to Stop Worrying and Love the Bomb',
  ],
};

/** The classes of the list, then of its items, in each layout. */
const LAYOUT_CLASSES = {
  rows: ['flex flex-col gap-3', 'p-4'],
  cards: ['grid grid-cols-2 gap-4 sm:grid-cols-3', 'aspect-2/3 p-4'],
  compact: ['flex flex-col gap-1', 'px-3 py-1.5 text-sm'],
};

/** The page, as main draws it, around the part that varies. */
export function PrototypePage() {
  const [listClasses, itemClasses] = LAYOUT_CLASSES[useVariant(LAYOUT)];
  const titles = TITLES[useVariant(DATA)];

  return (
    <AppShell>
      <Page
        title="Prototype"
        actions={
          <PrototypeControls>
            <VariantPicker axis={LAYOUT} />
            <VariantPicker axis={DATA} />
          </PrototypeControls>
        }
      >
        {titles.length === 0 ? (
          <p className="text-muted-foreground">Nothing here yet.</p>
        ) : (
          <ul className={listClasses}>
            {titles.map(title => (
              <li key={title} className={cn('rounded-lg border bg-card', itemClasses)}>
                {title}
              </li>
            ))}
          </ul>
        )}
      </Page>
    </AppShell>
  );
}
