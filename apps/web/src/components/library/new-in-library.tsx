import {Link} from '@tanstack/react-router';
import {useInstanceName} from '@watchclub/core/instance';
import {type NewInLibraryRow, useNewInLibrary} from '@watchclub/core/library/new-in-library';
import {ClapperboardIcon, LibraryIcon} from 'lucide-react';
import {useId} from 'react';
import {useTranslation} from 'react-i18next';
import {LibraryPoster} from '@/components/library/library-poster';
import {ScrollRow} from '@/components/scroll-row';
import {SectionFailed} from '@/components/something-went-wrong';
import {buttonVariants} from '@/components/ui/button';
import {Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle} from '@/components/ui/empty';

/**
 * What's new in the Library on Home, as in the Phoenix app: rows of posters that scroll sideways, or
 * an invitation to request something while the Library is empty. Nothing while it loads.
 */
export function NewInLibrarySection() {
  const {t} = useTranslation('core');
  const {status, rows, retry} = useNewInLibrary();

  switch (status) {
    case 'loading':
      return null;
    case 'failed':
      return <SectionFailed message={t($ => $.core.browse.loadFailed)} retry={retry} />;
    case 'done':
      break;
  }
  if (rows.length === 0) {
    return <EmptyLibrary />;
  }
  return rows.map(row => <PosterRow key={row.id} row={row} />);
}

/** A row of what's new in the Library, under its heading. */
function PosterRow({row}: {row: NewInLibraryRow}) {
  const headingId = useId();
  return (
    <section aria-labelledby={headingId} className="flex min-w-0 flex-col gap-4">
      <h2 id={headingId} className="font-heading text-xl font-semibold">
        {row.title}
      </h2>
      <ScrollRow list>
        {row.contents.map(content => (
          <li key={content.id} className="w-28 @3xl:w-36">
            <LibraryPoster content={content} width={144} />
          </li>
        ))}
      </ScrollRow>
    </section>
  );
}

/** The message Home shows while the Library is empty: what to request, and a link to Browse. */
function EmptyLibrary() {
  const {t} = useTranslation('core');
  const instanceName = useInstanceName();
  return (
    <Empty>
      <EmptyHeader>
        <EmptyMedia variant="icon">
          <LibraryIcon />
        </EmptyMedia>
        <EmptyTitle>{t($ => $.core.home.emptyLibrary, {name: instanceName})}</EmptyTitle>
        <EmptyDescription>{t($ => $.core.home.emptyLibraryDescription)}</EmptyDescription>
      </EmptyHeader>
      <Link to="/browse" className={buttonVariants({variant: 'secondary'})}>
        <ClapperboardIcon />
        {t($ => $.core.browse.title)}
      </Link>
    </Empty>
  );
}
