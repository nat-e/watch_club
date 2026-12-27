import {useQuery} from '@tanstack/react-query';
import {
  createFileRoute,
  Link,
  type SearchSchemaInput,
  stripSearchParams,
} from '@tanstack/react-router';
import type {MediaFile, MediaFilePage} from '@watchclub/api';
import {
  clearFilters,
  DEFAULT_MEDIA_BROWSER_QUERY,
  isFiltered,
  type MediaBrowserQuery,
  mediaFilesQuery,
  parseMediaBrowserQuery,
} from '@watchclub/core/library/media-files';
import {sourcesQuery} from '@watchclub/core/sources/sources';
import {cn} from 'cn';
import {
  DownloadIcon,
  FunnelXIcon,
  LibraryIcon,
  PanelRightIcon,
  TriangleAlertIcon,
} from 'lucide-react';
import {useTranslation} from 'react-i18next';
import {Page} from '@/components/layouts/page';
import {MediaBrowserFilters} from '@/components/library/media-browser-filters';
import {MediaFileDetails} from '@/components/library/media-file-details';
import {MediaFilesTable, MediaFilesTableSkeleton} from '@/components/library/media-files-table';
import {Button, buttonVariants} from '@/components/ui/button';
import {Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle} from '@/components/ui/empty';

/**
 * The Media Browser, where the Instance Administrator looks through every Media File, finds the
 * Unmatched ones, and matches them by hand or removes them, from a file's details beside the list.
 * Its URL holds what it shows, without the defaults, so Back undoes a filter and reload keeps the
 * file open. Narrow screens show the file's details in place of the list.
 */
export const Route = createFileRoute('/_shell/_admin/admin/media/')({
  // Links may leave out any of it
  validateSearch: (search: Partial<MediaBrowserQuery> & SearchSchemaInput) =>
    parseMediaBrowserQuery(search),
  search: {middlewares: [stripSearchParams(DEFAULT_MEDIA_BROWSER_QUERY)]},
  // The Sources' names, for the filter
  loader: ({context}) => context.queryClient.ensureQueryData(sourcesQuery),
  component: MediaBrowser,
});

function MediaBrowser() {
  const {t} = useTranslation('web');
  const query = Route.useSearch();
  const navigate = Route.useNavigate();
  const mediaFiles = useQuery(mediaFilesQuery(query));
  const page = mediaFiles.data;
  const selected = page?.media_files.find(mediaFile => mediaFile.id === query.selectedId);

  const showQuery = (newQuery: MediaBrowserQuery) => {
    void navigate({search: newQuery});
  };
  const select = (mediaFile: MediaFile | null) => {
    showQuery({...query, selectedId: mediaFile?.id ?? null});
  };

  if (page?.total_count === 0 && !isFiltered(query)) {
    return (
      <Page title={t($ => $.web.mediaBrowser.title)} width="full">
        <NoMediaFiles />
      </Page>
    );
  }
  return (
    <Page title={t($ => $.web.mediaBrowser.title)} width="full">
      {/* Narrow screens show the selected file's details instead of the list */}
      <p
        className={cn(
          'max-w-readable leading-7 text-muted-foreground',
          selected && 'max-xl:hidden',
        )}
      >
        {t($ => $.web.mediaBrowser.description)}
      </p>
      <div className="flex min-w-0 items-start gap-6">
        <div className={cn('flex min-w-0 flex-3 flex-col gap-4', selected && 'max-xl:hidden')}>
          <MediaBrowserFilters
            query={query}
            unmatchedCount={page?.unmatched_count}
            onQueryChange={showQuery}
          />
          <MediaFilesList
            page={page}
            hasFailed={mediaFiles.isError}
            retry={() => {
              void mediaFiles.refetch();
            }}
            query={query}
            onQueryChange={showQuery}
            onSelect={select}
          />
        </div>
        {/* Beside the list, under the page's bar as the list scrolls */}
        <section
          aria-label={t($ => $.web.mediaBrowser.details)}
          className={cn(
            'min-w-0 flex-2 rounded-card border bg-card shadow-card xl:sticky xl:top-20 xl:max-h-[calc(100dvh-6rem-var(--screen-bar-height))] xl:max-w-160 xl:min-w-96 xl:overflow-y-auto',
            !selected && 'max-xl:hidden',
          )}
        >
          {selected ? (
            <MediaFileDetails
              key={selected.id}
              mediaFile={selected}
              onClose={() => {
                select(null);
              }}
            />
          ) : (
            <NoFileSelected />
          )}
        </section>
      </div>
    </Page>
  );
}

/** The page of Media Files, or why there's none: it loads, it failed, or nothing matches. */
function MediaFilesList({
  page,
  hasFailed,
  retry,
  query,
  onQueryChange,
  onSelect,
}: {
  /** The page shown, the last one while the next loads */
  page?: MediaFilePage;
  hasFailed: boolean;
  retry: () => void;
  query: MediaBrowserQuery;
  onQueryChange: (query: MediaBrowserQuery) => void;
  onSelect: (mediaFile: MediaFile) => void;
}) {
  const {t} = useTranslation(['web', 'core']);
  if (hasFailed && !page) {
    return (
      <Empty className="p-6">
        <EmptyHeader>
          <EmptyMedia variant="icon">
            <TriangleAlertIcon />
          </EmptyMedia>
          <EmptyDescription>{t($ => $.core.errors.somethingWentWrong)}</EmptyDescription>
        </EmptyHeader>
        <Button variant="secondary" size="sm" onClick={retry}>
          {t($ => $.core.controls.tryAgain)}
        </Button>
      </Empty>
    );
  }
  if (!page) {
    return <MediaFilesTableSkeleton />;
  }
  if (page.total_count === 0) {
    return (
      <Empty className="p-6">
        <EmptyHeader>
          <EmptyMedia variant="icon">
            <FunnelXIcon />
          </EmptyMedia>
          <EmptyTitle>{t($ => $.web.mediaBrowser.noMatch)}</EmptyTitle>
          <EmptyDescription>{t($ => $.web.mediaBrowser.noMatchDescription)}</EmptyDescription>
        </EmptyHeader>
        <Button
          variant="secondary"
          size="sm"
          onClick={() => {
            onQueryChange(clearFilters(query));
          }}
        >
          {t($ => $.web.mediaBrowser.clearFilters)}
        </Button>
      </Empty>
    );
  }
  return (
    <MediaFilesTable page={page} query={query} onQueryChange={onQueryChange} onSelect={onSelect} />
  );
}

/** The Media Browser before any import brought a file in, with a link to the Sources. */
function NoMediaFiles() {
  const {t} = useTranslation('web');
  return (
    <Empty className="p-6">
      <EmptyHeader>
        <EmptyMedia variant="icon">
          <LibraryIcon />
        </EmptyMedia>
        <EmptyTitle>{t($ => $.web.mediaBrowser.noFiles)}</EmptyTitle>
        <EmptyDescription>{t($ => $.web.mediaBrowser.noFilesDescription)}</EmptyDescription>
      </EmptyHeader>
      <Link to="/admin/sources" className={buttonVariants()}>
        <DownloadIcon />
        {t($ => $.web.mediaBrowser.addSources)}
      </Link>
    </Empty>
  );
}

/** The details pane before a file is selected. */
function NoFileSelected() {
  const {t} = useTranslation('web');
  return (
    <Empty className="border-0 py-12">
      <EmptyHeader>
        <EmptyMedia variant="icon">
          <PanelRightIcon />
        </EmptyMedia>
        <EmptyTitle>{t($ => $.web.mediaBrowser.noFileSelected)}</EmptyTitle>
        <EmptyDescription>{t($ => $.web.mediaBrowser.selectFile)}</EmptyDescription>
      </EmptyHeader>
    </Empty>
  );
}
