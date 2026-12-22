import {Link} from '@tanstack/react-router';
import type {ContinueWatchingContent, ContinueWatchingItem} from '@watchclub/api';
import type {PlayOffer} from '@watchclub/core/contents/play-state';
import {
  useContinueWatching,
  useContinueWatchingCard,
} from '@watchclub/core/watch-progress/continue-watching';
import type {WatchedPercent} from '@watchclub/core/watch-progress/watch-progress';
import {cn} from 'cn';
import {EyeOffIcon, PlayIcon} from 'lucide-react';
import {useId} from 'react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {contentLink} from '@/components/contents/content-page';
import {SizedImage} from '@/components/contents/sized-image';
import {WatchedPercentBar} from '@/components/contents/watched-percent-bar';
import {OfferButton} from '@/components/requests/play-or-request-button';
import {ScrollRow} from '@/components/scroll-row';
import {Button} from '@/components/ui/button';

/**
 * The User's Continue Watching on Home, as in the Phoenix app: the latest in the spotlight, and the
 * others in Up next. Nothing when it's empty.
 *
 * Both show the Content's backdrop, never an Episode's still, which could spoil it.
 */
export function ContinueWatchingSections() {
  const {items, hide} = useContinueWatching();
  const [latest, ...upNext] = items;
  if (!latest) {
    return null;
  }

  /** Hides the item, and tells the User once it's saved, or that it failed. */
  function hideItem(item: ContinueWatchingItem) {
    void hide(item).then(({isHidden, text}) => {
      if (isHidden) {
        toast.success(text);
      } else {
        toast.error(text);
      }
    });
  }

  return (
    <>
      <Spotlight
        item={latest}
        onHide={() => {
          // The next item takes its place, and the keyboard's focus stays on Hide
          hideItem(latest);
        }}
      />
      {upNext.length > 0 && (
        <UpNext
          items={upNext}
          onHide={item => {
            // The card leaves with the focus, which goes to the next card, else the one before, else
            // the spotlight
            const index = items.indexOf(item);
            const neighbor = items[index + 1] ?? items[index - 1];
            if (neighbor) {
              document.getElementById(hideButtonId(neighbor.content))?.focus();
            }
            hideItem(item);
          }}
        />
      )}
    </>
  );
}

/** Returns the ID of the button that hides the Content, which gets the focus once another hides. */
function hideButtonId(content: ContinueWatchingContent): string {
  return `hide-${content.id}`;
}

/**
 * The latest item, on its backdrop from edge to edge, which fades on the left and at the bottom so
 * that the text stays readable. Without a backdrop, its blurred poster.
 */
function Spotlight({item, onHide}: {item: ContinueWatchingItem; onHide: () => void}) {
  const {t} = useTranslation('core');
  const {play, watched, timeLeft} = useContinueWatchingCard(item);
  const labelId = useId();
  const titleId = useId();
  const {content} = item;

  return (
    <section
      aria-labelledby={`${labelId} ${titleId}`}
      className={cn(
        '@container relative isolate -mx-page -mt-page-y flex items-end overflow-hidden px-page pt-section pb-cluster',
        // Only as tall as its text when there's no picture to show
        (content.backdrop ?? content.poster) && 'min-h-[min(60svh,34rem)]',
      )}
    >
      <div aria-hidden="true" className="absolute inset-0 -z-10">
        {content.backdrop ? (
          <SizedImage
            image={content.backdrop}
            width="full"
            className="size-full object-cover object-top"
          />
        ) : (
          content.poster && (
            <SizedImage
              image={content.poster}
              width={176}
              className="size-full scale-110 object-cover blur-2xl"
            />
          )
        )}
        <span className="absolute inset-0 bg-linear-to-r from-background via-background/60 to-transparent" />
        <span className="absolute inset-0 bg-linear-to-t from-background via-background/40 to-transparent" />
      </div>
      <div className="flex w-full max-w-xl flex-col gap-group">
        <div className="flex flex-col gap-related">
          <p id={labelId} className="font-heading text-sm font-semibold text-muted-foreground">
            {t($ => $.core.home.continueWatching)}
          </p>
          <h2
            id={titleId}
            className="line-clamp-3 font-heading text-3xl font-semibold text-balance @3xl:text-4xl"
          >
            <Link
              {...contentLink(content)}
              className="decoration-2 underline-offset-4 hover:underline"
            >
              {content.title}
            </Link>
          </h2>
          <div className="flex items-center gap-related text-sm text-muted-foreground">
            {watched && (
              <span className="relative h-1 w-24 overflow-hidden rounded-full">
                <WatchedPercentBar watched={watched} />
              </span>
            )}
            {timeLeft}
          </div>
        </div>
        <div className="flex items-start gap-related">
          <span className="flex min-w-48">
            <OfferButton offer={play} content={content} size="lg" />
          </span>
          <Button
            id={hideButtonId(content)}
            variant="overlay"
            size="lg"
            aria-label={t($ => $.core.home.hideContent, {title: content.title})}
            onClick={onHide}
          >
            <EyeOffIcon />
            {t($ => $.core.home.hide)}
          </Button>
        </div>
      </div>
    </section>
  );
}

/** The items after the latest, in a row that scrolls sideways. */
function UpNext({
  items,
  onHide,
}: {
  items: ContinueWatchingItem[];
  onHide: (item: ContinueWatchingItem) => void;
}) {
  const {t} = useTranslation('core');
  const headingId = useId();
  return (
    <section aria-labelledby={headingId} className="flex min-w-0 flex-col gap-4">
      <h2 id={headingId} className="font-heading text-xl font-semibold">
        {t($ => $.core.home.upNext)}
      </h2>
      <ScrollRow list>
        {items.map(item => (
          <UpNextCard
            key={item.content.id}
            item={item}
            onHide={() => {
              onHide(item);
            }}
          />
        ))}
      </ScrollRow>
    </section>
  );
}

/**
 * An item in Up next: its picture plays it, and its title opens the Content's page. Hide shows on
 * hover and on keyboard focus, and always on a screen that can't hover.
 */
function UpNextCard({item, onHide}: {item: ContinueWatchingItem; onHide: () => void}) {
  const {t} = useTranslation('core');
  const {play, watched, details} = useContinueWatchingCard(item);
  const detailsId = useId();
  const {content} = item;

  return (
    <li className="group/card flex w-64 flex-col gap-related @5xl:w-72">
      <div className="relative">
        <PlayPicture content={content} play={play} watched={watched} detailsId={detailsId} />
        <Button
          id={hideButtonId(content)}
          variant="secondary"
          size="icon"
          title={t($ => $.core.home.hide)}
          aria-label={t($ => $.core.home.hideContent, {title: content.title})}
          onClick={onHide}
          className="absolute top-related right-related rounded-full! opacity-0 shadow-overlay transition-opacity group-hover/card:opacity-100 focus-visible:opacity-100 [@media(hover:none)]:opacity-100"
        >
          <EyeOffIcon />
        </Button>
      </div>
      <div className="flex flex-col">
        <Link {...contentLink(content)} className="truncate font-semibold hover:underline">
          {content.title}
        </Link>
        <span id={detailsId} className="truncate text-sm text-muted-foreground">
          {details}
        </span>
      </div>
    </li>
  );
}

/**
 * The picture that plays the item, with the User's progress at its bottom. Disabled while what they
 * watch next isn't in the Library, which the card's details say.
 */
function PlayPicture({
  content,
  play,
  watched,
  detailsId,
}: {
  content: ContinueWatchingContent;
  play: PlayOffer;
  watched: WatchedPercent | null;
  /** The ID of the card's details */
  detailsId: string;
}) {
  const picture = (
    <>
      <ContentPicture content={content} />
      <span
        aria-hidden="true"
        className="absolute inset-0 m-auto grid size-control-lg place-items-center rounded-full bg-black/60 text-white transition-colors group-disabled/play:text-white/40 group-hover/play:bg-primary group-hover/play:text-primary-foreground"
      >
        <PlayIcon className="size-icon-lg" />
      </span>
      {watched && <WatchedPercentBar watched={watched} />}
    </>
  );
  const props = {
    'aria-label': play.labelWithTitle,
    'aria-describedby': detailsId,
    className: 'group/play relative block w-full overflow-hidden rounded-card',
  };
  return play.mediaId === null ? (
    <button type="button" disabled {...props}>
      {picture}
    </button>
  ) : (
    <Link to="/watch/$id" params={{id: play.mediaId}} {...props}>
      {picture}
    </Link>
  );
}

/** The Content's backdrop, else its poster in the middle, else its title. */
function ContentPicture({content}: {content: ContinueWatchingContent}) {
  return (
    <span className="flex aspect-video items-center justify-center bg-accent">
      {content.backdrop ? (
        <SizedImage image={content.backdrop} width={288} className="size-full object-cover" />
      ) : content.poster ? (
        <SizedImage image={content.poster} width={112} className="h-full" />
      ) : (
        <span className="line-clamp-2 px-group text-center font-heading text-lg font-semibold">
          {content.title}
        </span>
      )}
    </span>
  );
}
