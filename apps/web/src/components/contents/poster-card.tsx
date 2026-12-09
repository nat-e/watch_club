import {Link} from '@tanstack/react-router';
import type {ExternalContentId, Image} from '@watchclub/api';
import type {PosterFacts} from '@watchclub/core/contents/content';
import {cn} from 'cn';
import {StarIcon} from 'lucide-react';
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
 * hover or focus, over a shade, with its `facts` when given: its rating, original language and
 * year. A new one is ringed, with a New badge. `width` is the widest it shows, in pixels, for the
 * browser to download the smallest sharp size; its parent sets its width.
 */
export function PosterCard({
  content,
  width,
  facts,
  isNew = false,
}: {
  content: PosterCardContent;
  width: number;
  facts?: PosterFacts;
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
        {facts && <FactsLine facts={facts} />}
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

/** "★ 7.9 🇫🇷 2001", each fact when the Content has it, on the shade. */
function FactsLine({facts}: {facts: PosterFacts}) {
  const {t} = useTranslation('core');
  return (
    <span className="flex items-center gap-related text-xs text-white/80">
      {facts.rating && (
        <span className="inline-flex items-center gap-tight font-semibold text-white">
          <StarIcon className="size-3.5 fill-current text-warning" />
          {facts.rating}
        </span>
      )}
      {facts.originalLanguage && (
        <span
          title={t($ => $.core.contents.originalLanguage, {
            language: facts.originalLanguage.name,
          })}
          className="text-base leading-none"
        >
          {facts.originalLanguage.flag}
        </span>
      )}
      {facts.date && <span>{facts.date}</span>}
    </span>
  );
}
