import {Link} from '@tanstack/react-router';
import type {ExternalContentId, Image} from '@watchclub/api';
import {cn} from 'cn';
import {useId} from 'react';
import {useTranslation} from 'react-i18next';
import {contentLink} from '@/components/contents/content-page';
import {Poster} from '@/components/contents/poster';
import {Badge} from '@/components/ui/badge';

/** A Content as a poster card shows it. */
interface PosterCardContent extends ExternalContentId {
  title: string;
  poster: Image | null;
}

/**
 * A Content's poster that opens its page, as the Phoenix app's poster card: its title shows on
 * hover or focus, over a shade. A new one is ringed, with a New badge. `width` is the widest it
 * shows, in pixels, for the browser to download the smallest sharp size; its parent sets its width.
 */
export function PosterCard({
  content,
  width,
  isNew = false,
}: {
  content: PosterCardContent;
  width: number;
  isNew?: boolean;
}) {
  const {t} = useTranslation('core');
  const badgeId = useId();
  return (
    <div className="group relative">
      <Poster
        image={content.poster}
        width={width}
        className={cn(
          'w-full shadow-card',
          isNew && 'ring-2 ring-highlight ring-offset-2 ring-offset-background',
        )}
      />
      <span className="absolute top-related right-related flex flex-col items-end gap-tight">
        {isNew && (
          <Badge id={badgeId} variant="highlight" size="sm" aria-hidden="true">
            {t($ => $.core.myRequests.new)}
          </Badge>
        )}
      </span>
      <span
        aria-hidden="true"
        className="absolute inset-0 flex flex-col justify-end gap-related rounded-lg bg-linear-to-t from-black/90 via-black/60 to-transparent p-related opacity-0 transition-opacity duration-200 group-focus-within:opacity-100 group-hover:opacity-100"
      >
        <span className="line-clamp-3 text-sm font-semibold text-white">{content.title}</span>
      </span>
      {/* The link reads the badge */}
      <Link
        {...contentLink(content)}
        aria-label={content.title}
        aria-describedby={isNew ? badgeId : undefined}
        className="absolute inset-0 rounded-lg"
      />
    </div>
  );
}
