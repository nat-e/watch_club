import type {MediaFile, MediaFilePage, MediaFileSort} from '@watchclub/api';
import type {LanguageLabel} from '@watchclub/core/l10n';
import {
  type MediaBrowserQuery,
  mediaFileDetails,
  mediaFilesPagination,
  sortBy,
  sortDirection,
} from '@watchclub/core/library/media-files';
import {cn} from 'cn';
import {
  ArrowDownIcon,
  ArrowUpIcon,
  ChevronLeftIcon,
  ChevronRightIcon,
  ChevronsUpDownIcon,
  FileQuestionIcon,
} from 'lucide-react';
import type {ReactNode} from 'react';
import {useTranslation} from 'react-i18next';
import {MEDIA_TYPE_ICONS} from '@/components/contents/content-type-icons';
import {MediaFilePoster} from '@/components/library/media-file-poster';
import {useMediaTypeNames} from '@/components/sources/texts';
import {Badge} from '@/components/ui/badge';
import {Button} from '@/components/ui/button';
import {Skeleton} from '@/components/ui/skeleton';
import {Table, TableBody, TableCell, TableHead, TableHeader, TableRow} from '@/components/ui/table';

/** The most flags a cell of languages shows, before it counts the others */
const MAX_FLAGS = 3;

/** The rows that stand for the first page while it loads */
const SKELETON_ROWS = Array.from({length: 8}, (_, position) => position);

/**
 * A page of the Media Browser, as in the Phoenix app: each file's Content or name, its Media Type,
 * its audio and subtitle languages and when it was added, then the pages. Title and Added sort it.
 * Narrower tables leave out columns, and the narrowest show when a file was added under its name.
 */
export function MediaFilesTable({
  page,
  query,
  onQueryChange,
  onSelect,
}: {
  page: MediaFilePage;
  query: MediaBrowserQuery;
  onQueryChange: (query: MediaBrowserQuery) => void;
  onSelect: (mediaFile: MediaFile) => void;
}) {
  const {t} = useTranslation('web');
  return (
    // A container, for the columns that narrow tables leave out
    <div className="@container flex flex-col gap-3">
      <Table>
        <TableHeader>
          <TableRow>
            <SortableHead
              sort="title"
              query={query}
              onQueryChange={onQueryChange}
              className="w-full"
            >
              {t($ => $.web.mediaBrowser.columns.title)}
            </SortableHead>
            <TableHead className="hidden @xl:table-cell">
              {t($ => $.web.mediaBrowser.columns.mediaType)}
            </TableHead>
            <TableHead className="hidden @3xl:table-cell">
              {t($ => $.web.mediaBrowser.columns.audio)}
            </TableHead>
            <TableHead className="hidden @3xl:table-cell">
              {t($ => $.web.mediaBrowser.columns.subtitles)}
            </TableHead>
            <SortableHead
              sort="added"
              query={query}
              onQueryChange={onQueryChange}
              className="hidden @sm:table-cell"
            >
              {t($ => $.web.mediaBrowser.columns.added)}
            </SortableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {page.media_files.map(mediaFile => (
            <MediaFileRow
              key={mediaFile.id}
              mediaFile={mediaFile}
              isSelected={mediaFile.id === query.selectedId}
              onSelect={() => {
                onSelect(mediaFile);
              }}
            />
          ))}
        </TableBody>
      </Table>
      <Pagination
        page={page}
        onPageChange={number => {
          onQueryChange({...query, page: number});
        }}
      />
    </div>
  );
}

/** A column's head that sorts the table by it, then the other way, with an arrow once it does. */
function SortableHead({
  sort,
  query,
  onQueryChange,
  className,
  children,
}: {
  sort: MediaFileSort;
  query: MediaBrowserQuery;
  onQueryChange: (query: MediaBrowserQuery) => void;
  className?: string;
  children: ReactNode;
}) {
  const direction = query.sort === sort ? sortDirection(query) : null;
  let arrow = <ChevronsUpDownIcon className="size-3.5 text-subtle-foreground" />;
  if (direction === 'ascending') {
    arrow = <ArrowUpIcon className="size-3.5" />;
  } else if (direction === 'descending') {
    arrow = <ArrowDownIcon className="size-3.5" />;
  }
  return (
    <TableHead className={className} aria-sort={direction ?? undefined}>
      <button
        type="button"
        onClick={() => {
          onQueryChange(sortBy(query, sort));
        }}
        className={cn(
          '-ml-2 inline-flex h-8 items-center gap-1 rounded-md px-2 uppercase transition-colors outline-none hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-focus-ring',
          direction && 'text-foreground',
        )}
      >
        {children}
        {arrow}
      </button>
    </TableHead>
  );
}

/**
 * A Media File: its poster, its Content's title with its TV Show Episodes or year, or its name when
 * it's Unmatched, then the columns. The whole row opens its details; its title is the button
 * keyboards reach.
 */
function MediaFileRow({
  mediaFile,
  isSelected,
  onSelect,
}: {
  mediaFile: MediaFile;
  isSelected: boolean;
  onSelect: () => void;
}) {
  const {t, i18n} = useTranslation('web');
  const mediaTypeNames = useMediaTypeNames();
  const details = mediaFileDetails(mediaFile, i18n.language);
  const MediaTypeIcon = MEDIA_TYPE_ICONS[mediaFile.media_type];

  return (
    <TableRow
      data-state={isSelected ? 'selected' : undefined}
      onClick={onSelect}
      className="cursor-pointer has-focus-visible:outline-2 has-focus-visible:-outline-offset-2 has-focus-visible:outline-ring"
    >
      <TableCell className="w-full max-w-0">
        <div className="flex min-w-0 items-center gap-3">
          <MediaFilePoster mediaFile={mediaFile} width={32} className="w-8" />
          <div className="flex min-w-0 flex-1 flex-col gap-1">
            <button
              type="button"
              aria-current={isSelected ? 'true' : undefined}
              className="flex min-w-0 items-center gap-2 text-start outline-none"
            >
              <span className="truncate font-semibold">{details.title}</span>
              {mediaFile.content &&
                (details.partNames.length > 0 ? (
                  <Badge variant="secondary" size="sm" className="tabular-nums">
                    {details.partNames.join(' · ')}
                  </Badge>
                ) : (
                  details.date && (
                    <span className="shrink-0 text-subtle-foreground">{details.date}</span>
                  )
                ))}
            </button>
            <div className="flex min-w-0 items-center gap-2 text-xs text-subtle-foreground">
              {mediaFile.content ? (
                <span className="min-w-0 flex-1 truncate" title={details.fileName}>
                  {details.fileName}
                </span>
              ) : (
                <span className="flex-1">
                  <Badge variant="highlight" size="sm">
                    <FileQuestionIcon />
                    {t($ => $.web.mediaBrowser.unmatched)}
                  </Badge>
                </span>
              )}
              <time dateTime={mediaFile.added_at} className="shrink-0 @sm:hidden">
                {details.added}
              </time>
            </div>
          </div>
        </div>
      </TableCell>
      <TableCell className="hidden text-muted-foreground @xl:table-cell">
        <span className="flex items-center gap-2">
          <MediaTypeIcon className="size-4 shrink-0" />
          {mediaTypeNames[mediaFile.media_type]}
        </span>
      </TableCell>
      <TableCell className="hidden @3xl:table-cell">
        <LanguageFlags languages={details.audioLanguages} />
      </TableCell>
      <TableCell className="hidden @3xl:table-cell">
        <LanguageFlags languages={details.subtitleLanguages} />
      </TableCell>
      <TableCell className="hidden text-muted-foreground @sm:table-cell">
        <time dateTime={mediaFile.added_at}>{details.added}</time>
      </TableCell>
    </TableRow>
  );
}

/** The flags of the first languages, named on hover, then the number of the others. */
function LanguageFlags({languages}: {languages: readonly LanguageLabel[]}) {
  if (languages.length === 0) {
    // i18next-instrument-ignore: a dash for none, the same in every language
    return <span className="text-xs text-subtle-foreground">—</span>;
  }
  const others = languages.length - MAX_FLAGS;
  return (
    <span className="flex items-center gap-0.5 whitespace-nowrap">
      {languages.slice(0, MAX_FLAGS).map(language => (
        <span
          key={language.name}
          role="img"
          aria-label={language.name}
          title={language.name}
          className="text-base leading-none"
        >
          {language.flag}
        </span>
      ))}
      {/* i18next-instrument-ignore: a count, the same in every language */}
      {others > 0 && <span className="text-xs text-subtle-foreground">+{others}</span>}
    </span>
  );
}

/**
 * The page's place among the others, and the buttons to the first and last pages and those next to
 * this one. Narrow tables show this page's number in place of the buttons.
 */
function Pagination({
  page,
  onPageChange,
}: {
  page: MediaFilePage;
  onPageChange: (page: number) => void;
}) {
  const {t} = useTranslation('web');
  const {firstPosition, lastPosition, pageCount, pages} = mediaFilesPagination(page);
  return (
    <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 text-sm text-muted-foreground">
      <p className="tabular-nums">
        {t($ => $.web.mediaBrowser.range, {
          first: firstPosition,
          last: lastPosition,
          total: page.total_count,
        })}
      </p>
      {pageCount > 1 && (
        <nav aria-label={t($ => $.web.mediaBrowser.pages)} className="flex items-center gap-1">
          <Button
            variant="ghost"
            size="icon-sm"
            disabled={page.page === 1}
            aria-label={t($ => $.web.mediaBrowser.previousPage)}
            onClick={() => {
              onPageChange(page.page - 1);
            }}
          >
            <ChevronLeftIcon />
          </Button>
          {pages.map((number, position) =>
            number === null ? (
              // i18next-instrument-ignore: a gap between pages, the same in every language
              <span
                // biome-ignore lint/suspicious/noArrayIndexKey: a gap is only its place
                key={`gap-${position}`}
                aria-hidden="true"
                className="w-6 text-center max-md:hidden"
              >
                …
              </span>
            ) : (
              <Button
                key={number}
                variant="ghost"
                size="sm"
                aria-current={number === page.page ? 'page' : undefined}
                aria-label={t($ => $.web.mediaBrowser.page, {page: number})}
                onClick={() => {
                  onPageChange(number);
                }}
                className={cn(
                  'min-w-8 justify-center px-2 tabular-nums max-md:hidden',
                  number === page.page && 'bg-selected text-foreground',
                )}
              >
                {number}
              </Button>
            ),
          )}
          <span className="px-2 tabular-nums md:hidden">
            {t($ => $.web.mediaBrowser.pageOf, {page: page.page, pageCount})}
          </span>
          <Button
            variant="ghost"
            size="icon-sm"
            disabled={page.page === pageCount}
            aria-label={t($ => $.web.mediaBrowser.nextPage)}
            onClick={() => {
              onPageChange(page.page + 1);
            }}
          >
            <ChevronRightIcon />
          </Button>
        </nav>
      )}
    </div>
  );
}

/** The table that stands for the first page while it loads. */
export function MediaFilesTableSkeleton() {
  return (
    <div className="flex flex-col gap-2" aria-hidden="true">
      {SKELETON_ROWS.map(row => (
        <div key={row} className="flex items-center gap-3 p-2">
          <Skeleton className="aspect-2/3 w-8 rounded-md" />
          <span className="flex flex-1 flex-col gap-2">
            <Skeleton className="h-3 w-1/2 rounded-full" />
            <Skeleton className="h-3 w-1/4 rounded-full" />
          </span>
        </div>
      ))}
    </div>
  );
}
