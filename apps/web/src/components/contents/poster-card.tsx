import {Link} from '@tanstack/react-router';
import type {ExternalContentId, Image, UserSummary} from '@watchclub/api';
import type {PosterDetails} from '@watchclub/core/contents/content';
import {useRecommendersLabel} from '@watchclub/core/conversations/words';
import type {WatchBadge} from '@watchclub/core/watch-progress/watch-progress';
import {cn} from 'cn';
import {StarIcon} from 'lucide-react';
import {type ReactNode, useCallback, useEffect, useId, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {UserAvatars} from '@/components/accounts/user-avatar';
import {contentLink} from '@/components/contents/content-page';
import {Poster} from '@/components/contents/poster';
import {WatchBadgeIcon} from '@/components/contents/watch-badge-icon';
import {Badge} from '@/components/ui/badge';

/** The most recommenders whose avatars show, which leaves room for the badges on a phone */
const MAX_RECOMMENDER_AVATARS = 3;

/** A Content as a poster card shows it. */
interface PosterCardContent extends ExternalContentId {
  title: string;
  poster: Image | null;
}

/**
 * Hides the poster that a tap revealed, so that only one shows its title and its action at a time
 * on a screen that can't hover.
 */
let hideRevealedPoster: (() => void) | null = null;

/** A poster that a tap reveals, and the tap that reveals it. */
interface TapToReveal {
  /** Whether this poster shows its title and its action */
  isRevealed: boolean;
  /** Reveals it, and hides the poster that a tap revealed before */
  reveal: () => void;
}

/**
 * Reveals a poster's title and action on the first tap, where the User can't hover, and hides the
 * one another poster revealed: only one shows them at a time.
 */
function useTapToReveal(): TapToReveal {
  const [isRevealed, setIsRevealed] = useState(false);
  const hide = useCallback(() => {
    setIsRevealed(false);
  }, []);

  // A poster that leaves the screen while revealed leaves nothing to hide behind
  useEffect(
    () => () => {
      if (hideRevealedPoster === hide) {
        hideRevealedPoster = null;
      }
    },
    [hide],
  );

  return {
    isRevealed,
    reveal: () => {
      hideRevealedPoster?.();
      hideRevealedPoster = hide;
      setIsRevealed(true);
    },
  };
}

/**
 * A Content's poster that opens its page, as the Phoenix app's poster card: its title shows on
 * hover or focus, over a shade, with its `details` when given: its rating, original language and
 * year, and its `actionButton`, such as its Play or Request button. A new one is ringed, with a New
 * badge, and one the User watched or is watching has its `watchBadge`. One that `recommenders`
 * recommended to the User has the avatars of the first ones. `width` is the widest it shows, in
 * pixels, for the browser to download the smallest sharp size; its parent sets its width.
 *
 * On a screen that can't hover, the first tap on a card with an action shows them, and the next
 * one opens the Content or does the action.
 */
export function PosterCard({
  content,
  width,
  details,
  actionButton,
  watchBadge = null,
  recommenders = [],
  isNew = false,
}: {
  content: PosterCardContent;
  width: number;
  details?: PosterDetails;
  actionButton?: ReactNode;
  watchBadge?: WatchBadge | null;
  recommenders?: readonly UserSummary[];
  isNew?: boolean;
}) {
  const {t} = useTranslation('core');
  const recommendersLabel = useRecommendersLabel(recommenders);
  const recommendersId = useId();
  const newBadgeId = useId();
  const watchBadgeId = useId();
  const descriptionIds = [
    recommendersLabel === null ? null : recommendersId,
    isNew ? newBadgeId : null,
    watchBadge ? watchBadgeId : null,
  ].filter(id => id !== null);
  const {isRevealed, reveal} = useTapToReveal();

  return (
    <div className="group relative" data-revealed={isRevealed ? '' : undefined}>
      <Poster
        image={content.poster}
        width={width}
        className={cn(
          'w-full shadow-card',
          isNew && 'ring-2 ring-highlight ring-offset-2 ring-offset-background',
        )}
      />
      {recommendersLabel !== null && (
        <span
          id={recommendersId}
          role="img"
          aria-hidden="true"
          aria-label={recommendersLabel}
          className="absolute top-related left-related flex"
        >
          <UserAvatars
            users={recommenders.slice(0, MAX_RECOMMENDER_AVATARS)}
            ring="ring-background"
          />
        </span>
      )}
      <span className="absolute top-related right-related flex flex-col items-end gap-tight">
        {isNew && (
          <Badge id={newBadgeId} variant="highlight" size="sm" aria-hidden="true">
            {t($ => $.core.myRequests.new)}
          </Badge>
        )}
        {watchBadge && <PosterWatchBadge id={watchBadgeId} badge={watchBadge} />}
      </span>
      <span
        aria-hidden="true"
        className="absolute inset-0 flex flex-col justify-end gap-related rounded-lg bg-linear-to-t from-black/90 via-black/60 to-transparent p-related opacity-0 transition-opacity duration-200 group-focus-within:opacity-100 group-hover:opacity-100 group-data-revealed:opacity-100"
      >
        <span className="line-clamp-3 text-sm font-semibold text-white">{content.title}</span>
        {details && <DetailsLine details={details} />}
      </span>
      {/* The link reads who recommended it and the badges */}
      <Link
        {...contentLink(content)}
        aria-label={content.title}
        aria-describedby={descriptionIds.length > 0 ? descriptionIds.join(' ') : undefined}
        className="absolute inset-0 rounded-lg"
      />
      {actionButton && (
        <>
          {/* Only the action takes clicks, whether it's a button or a link, such as Play: a
              disabled one lets them through to the Content's link. So does the rest, except what
              has a tooltip, where the User can hover to read it */}
          <div className="pointer-events-none absolute inset-0 grid place-items-center opacity-0 transition-opacity duration-200 group-focus-within:opacity-100 group-hover:opacity-100 group-data-revealed:opacity-100 [&_:is(a,button)]:pointer-events-auto [@media(hover:hover)]:[&_[title]:not(:disabled)]:pointer-events-auto">
            {actionButton}
          </div>
          {/* Screen readers and the keyboard reach the link and the action themselves */}
          <button
            type="button"
            aria-hidden="true"
            tabIndex={-1}
            onClick={reveal}
            className="absolute inset-0 rounded-lg group-data-revealed:hidden [@media(hover:hover)]:hidden"
          />
        </>
      )}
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

/** "★ 6.8 🇫🇷 2003", each detail when the Content has it, on the shade. */
function DetailsLine({details}: {details: PosterDetails}) {
  const {t} = useTranslation('core');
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
            language: details.originalLanguage.name,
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
