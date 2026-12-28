import {Link} from '@tanstack/react-router';
import type {PosterContent} from '@watchclub/api';
import {type PosterDetails, posterDetails} from '@watchclub/core/contents/content';
import {type PosterReveal, usePosterReveal} from '@watchclub/core/contents/poster-reveal';
import {usePosterRecommenders} from '@watchclub/core/conversations/words';
import {useWatchBadge, type WatchBadge} from '@watchclub/core/watch-progress/watch-progress';
import {cn} from 'cn';
import {StarIcon} from 'lucide-react';
import {type RefObject, useEffect, useId, useRef} from 'react';
import {useTranslation} from 'react-i18next';
import {UserAvatars} from '@/components/accounts/user-avatar';
import {contentLink} from '@/components/contents/content-page';
import {Poster} from '@/components/contents/poster';
import {WatchBadgeIcon} from '@/components/contents/watch-badge-icon';
import {PlayOrRequestButton} from '@/components/requests/play-or-request-button';
import {Badge} from '@/components/ui/badge';

/**
 * Hides the poster in `card` once the User taps outside it or scrolls, while a tap has revealed it.
 */
function useHideOnTapElsewhere(
  card: RefObject<HTMLElement | null>,
  {isRevealed, hide}: PosterReveal,
): void {
  useEffect(() => {
    if (!isRevealed) {
      return;
    }
    const hideOutside = (event: PointerEvent) => {
      if (event.target instanceof Node && !card.current?.contains(event.target)) {
        hide();
      }
    };
    // Scrolls don't bubble: the page's and its rows' are caught on their way down
    document.addEventListener('pointerdown', hideOutside);
    document.addEventListener('scroll', hide, {capture: true});
    return () => {
      document.removeEventListener('pointerdown', hideOutside);
      document.removeEventListener('scroll', hide, {capture: true});
    };
  }, [card, isRevealed, hide]);
}

/**
 * A Content's poster that opens its page, in Browse, on Home and in My Requests: its title shows on
 * hover or focus, over a shade, with its rating, original language and year, and its Play or Request
 * button. One the User watched or is watching has a badge, and one that friends recommended to them
 * has their avatars. `isNew` rings it, with a New badge. `width` is the widest it shows, in pixels,
 * for the browser to download the smallest sharp size; its parent sets its width.
 *
 * On a screen that can't hover, the first tap on a card shows them, and the next one opens the
 * Content or does the action. A tap elsewhere or a scroll hides them.
 */
export function PosterCard({
  content,
  width,
  isNew = false,
}: {
  content: PosterContent;
  width: number;
  isNew?: boolean;
}) {
  const {t, i18n} = useTranslation('core');
  const watchBadge = useWatchBadge(content);
  const recommenders = usePosterRecommenders(content.recommenders);
  const recommendersId = useId();
  const newBadgeId = useId();
  const watchBadgeId = useId();
  const descriptionIds = [
    recommenders ? recommendersId : null,
    isNew ? newBadgeId : null,
    watchBadge ? watchBadgeId : null,
  ].filter(id => id !== null);
  const card = useRef<HTMLDivElement>(null);
  const posterReveal = usePosterReveal();
  const {isRevealed, reveal} = posterReveal;
  useHideOnTapElsewhere(card, posterReveal);

  return (
    <div ref={card} className="group relative" data-revealed={isRevealed ? '' : undefined}>
      <Poster
        image={content.poster}
        width={width}
        className={cn(
          'w-full shadow-card',
          isNew && 'ring-2 ring-highlight ring-offset-2 ring-offset-background',
        )}
      />
      {/* The watched badge goes under the New one, or in the corner beside the recommenders. The New
          one then moves under them, on the left, when it doesn't fit: both stay off the action */}
      <span
        className={cn(
          'absolute inset-x-related top-related flex gap-tight',
          recommenders ? 'items-start' : 'flex-col items-end',
        )}
      >
        {(recommenders || isNew) && (
          <span className="flex min-w-0 flex-1 flex-wrap items-start gap-tight">
            {recommenders && (
              <span
                id={recommendersId}
                role="img"
                aria-hidden="true"
                aria-label={recommenders.label}
                className="mr-auto flex"
              >
                <UserAvatars users={recommenders.users} ring="ring-background" />
              </span>
            )}
            {isNew && (
              <Badge
                id={newBadgeId}
                variant="highlight"
                size="sm"
                aria-hidden="true"
                className={watchBadge ? undefined : 'ml-auto'}
              >
                {t($ => $.core.myRequests.new)}
              </Badge>
            )}
          </span>
        )}
        {watchBadge && <PosterWatchBadge id={watchBadgeId} badge={watchBadge} />}
      </span>
      <span
        aria-hidden="true"
        className="absolute inset-0 flex flex-col justify-end gap-related rounded-lg bg-linear-to-t from-black/90 via-black/60 to-transparent p-related opacity-0 transition-opacity duration-200 group-focus-within:opacity-100 group-hover:opacity-100 group-data-revealed:opacity-100"
      >
        <span className="line-clamp-3 text-sm font-semibold text-white">{content.title}</span>
        <DetailsLine details={posterDetails(content, i18n.language)} />
      </span>
      {/* The link reads who recommended it and the badges */}
      <Link
        {...contentLink(content)}
        aria-label={content.title}
        aria-describedby={descriptionIds.length > 0 ? descriptionIds.join(' ') : undefined}
        className="absolute inset-0 rounded-lg"
      />
      {/* Only the action takes clicks, whether it's a button or a link, such as Play: a disabled one
          lets them through to the Content's link. So does the rest, except what has a tooltip, where
          the User can hover to read it */}
      <div className="pointer-events-none absolute inset-0 grid place-items-center opacity-0 transition-opacity duration-200 group-focus-within:opacity-100 group-hover:opacity-100 group-data-revealed:opacity-100 [&_:is(a,button)]:pointer-events-auto [@media(hover:hover)]:[&_[title]:not(:disabled)]:pointer-events-auto">
        <PlayOrRequestButton content={content} size="poster" />
      </div>
      {/* Screen readers and the keyboard reach the link and the action themselves */}
      <button
        type="button"
        aria-hidden="true"
        tabIndex={-1}
        onClick={reveal}
        className="absolute inset-0 rounded-lg group-data-revealed:hidden [@media(hover:hover)]:hidden"
      />
    </div>
  );
}

/** A check on the poster of a Content the User watched, or a half circle on one in progress. */
function PosterWatchBadge({id, badge}: {id: string; badge: WatchBadge}) {
  return (
    <span
      id={id}
      role="img"
      aria-hidden="true"
      aria-label={badge.label}
      title={badge.label}
      className="grid size-7 place-items-center rounded-full bg-black/80"
    >
      <WatchBadgeIcon isWatched={badge.isWatched} className="size-icon-sm" />
    </span>
  );
}

/** "★ 6.8 🇫🇷 2003", each detail when the Content has it, on the shade, or nothing. */
function DetailsLine({details}: {details: PosterDetails}) {
  const {t} = useTranslation('core');
  if (details.rating === null && details.originalLanguage === null && details.date === null) {
    return null;
  }
  return (
    <span className="flex items-center gap-related text-xs text-white/80">
      {details.rating && (
        <span className="inline-flex items-center gap-tight font-semibold text-white">
          <StarIcon className="size-3.5 fill-current text-warning" />
          {details.rating}
        </span>
      )}
      {details.originalLanguage && (
        <span
          title={t($ => $.core.contents.originalLanguage, {
            language: details.originalLanguage.nameInText,
          })}
          className="text-base leading-none"
        >
          {details.originalLanguage.flag}
        </span>
      )}
      {details.date && <span>{details.date}</span>}
    </span>
  );
}
