import type {ContentType, LibraryContent} from '@watchclub/api';
import {posterDetails} from '@watchclub/core/contents/content';
import {type Library, useEmptyLibraryText} from '@watchclub/core/library/browse';
import {useWatchBadge} from '@watchclub/core/watch-progress/watch-progress';
import {FunnelXIcon, TriangleAlertIcon} from 'lucide-react';
import {useTranslation} from 'react-i18next';
import {CONTENT_TYPE_ICONS} from '@/components/contents/content-type-icons';
import {PosterCard} from '@/components/contents/poster-card';
import {LoadMore} from '@/components/load-more';
import {PlayOrRequestButton} from '@/components/requests/play-or-request-button';
import {Button} from '@/components/ui/button';
import {Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle} from '@/components/ui/empty';
import {Skeleton} from '@/components/ui/skeleton';

/** The widest a poster shows, in pixels, which picks the size of its image */
const POSTER_WIDTH = 240;

/** The poster's grid: three columns on phones, as many as fit elsewhere. */
const GRID_CLASSES =
  'grid grid-cols-3 gap-x-related gap-y-group @lg:grid-cols-[repeat(auto-fill,minmax(8.5rem,1fr))] @lg:gap-x-group';

/** The posters that stand for the first page while it loads */
const SKELETON_POSTERS = Array.from({length: 12}, (_, position) => position);

/**
 * The Library's Content that Browse shows, as posters that load more as the User scrolls, or why
 * there's none: nothing matches the filters, which it offers to clear, or the Library has no
 * Content of the type.
 */
export function LibraryPosters({
  library,
  contentType,
  isFiltered,
  onClearFilters,
}: {
  library: Library;
  contentType: ContentType;
  isFiltered: boolean;
  onClearFilters: () => void;
}) {
  const {t} = useTranslation('core');

  switch (library.status) {
    case 'loading':
      return (
        <div className="@container">
          <div aria-hidden="true" className={GRID_CLASSES}>
            {SKELETON_POSTERS.map(poster => (
              <Skeleton key={poster} className="aspect-2/3 w-full rounded-lg" />
            ))}
          </div>
        </div>
      );
    case 'failed':
      return (
        <Empty className="p-6">
          <EmptyHeader>
            <EmptyMedia variant="icon">
              <TriangleAlertIcon />
            </EmptyMedia>
            <EmptyDescription>{t($ => $.core.browse.loadFailed)}</EmptyDescription>
          </EmptyHeader>
          <Button variant="secondary" size="sm" onClick={library.retry}>
            {t($ => $.core.controls.tryAgain)}
          </Button>
        </Empty>
      );
    case 'done':
      break;
  }
  if (library.contents.length === 0) {
    return isFiltered ? (
      <NoMatch onClearFilters={onClearFilters} />
    ) : (
      <EmptyLibrary contentType={contentType} />
    );
  }

  return (
    <div className="@container">
      <ul className={GRID_CLASSES}>
        {library.contents.map(content => (
          <li key={content.id}>
            <LibraryPoster content={content} />
          </li>
        ))}
      </ul>
      {library.hasMore && (
        <LoadMore loadMore={library.loadMore} loadedPages={library.loadedPages} />
      )}
    </div>
  );
}

/** A Content's poster in Browse, with its badge, its details and its Play or Request button. */
function LibraryPoster({content}: {content: LibraryContent}) {
  const {i18n} = useTranslation('core');
  const watchBadge = useWatchBadge(content);
  return (
    <PosterCard
      content={content}
      width={POSTER_WIDTH}
      details={posterDetails(content, i18n.language)}
      watchBadge={watchBadge}
      actionButton={<PlayOrRequestButton content={content} size="poster" />}
    />
  );
}

/** The message Browse shows when nothing matches its filters, with a button that clears them. */
function NoMatch({onClearFilters}: {onClearFilters: () => void}) {
  const {t} = useTranslation('core');
  return (
    <Empty className="p-6">
      <EmptyHeader>
        <EmptyMedia variant="icon">
          <FunnelXIcon />
        </EmptyMedia>
        <EmptyTitle>{t($ => $.core.browse.noMatch)}</EmptyTitle>
        <EmptyDescription>{t($ => $.core.browse.noMatchDescription)}</EmptyDescription>
      </EmptyHeader>
      <Button variant="secondary" size="sm" onClick={onClearFilters}>
        {t($ => $.core.browse.clearFilters)}
      </Button>
    </Empty>
  );
}

/** The message Browse shows when the Library has no Content of the type. */
function EmptyLibrary({contentType}: {contentType: ContentType}) {
  const {title, description} = useEmptyLibraryText(contentType);
  const Icon = CONTENT_TYPE_ICONS[contentType];
  return (
    <Empty className="p-6">
      <EmptyHeader>
        <EmptyMedia variant="icon">
          <Icon />
        </EmptyMedia>
        <EmptyTitle>{title}</EmptyTitle>
        <EmptyDescription>{description}</EmptyDescription>
      </EmptyHeader>
    </Empty>
  );
}
