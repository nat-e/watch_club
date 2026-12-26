import {Link} from '@tanstack/react-router';
import type {ContinueWatchingContent, ContinueWatchingItem} from '@watchclub/api';
import type {PlayOffer} from '@watchclub/core/contents/play-state';
import {
  type ContinueWatching,
  useContinueWatchingCard,
} from '@watchclub/core/watch-progress/watch-progress';
import {cn} from 'cn';
import {EyeOffIcon, LoaderCircleIcon, PlayIcon} from 'lucide-react';
import {type ReactNode, type RefObject, useId, useRef} from 'react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {contentLink} from '@/components/contents/content-page';
import {SizedImage} from '@/components/contents/sized-image';
import {WatchedPercentBar} from '@/components/contents/watched-percent-bar';
import {PlayButton} from '@/components/playback/play-button';
import {OfferButton} from '@/components/requests/play-or-request-button';
import {ScrollRow} from '@/components/scroll-row';
import {SectionFailed} from '@/components/something-went-wrong';
import {Button} from '@/components/ui/button';

/**
 * The User's Continue Watching on Home: the latest in the spotlight, or an error when it fails to
 * load. `children` places Up next among the rest of Home: null when no other item follows.
 */
export function ContinueWatchingSections({
  continueWatching,
  children,
}: {
  continueWatching: ContinueWatching;
  children: (upNext: ReactNode) => ReactNode;
}) {
  const {focusTarget, hideItem} = useHideItem(continueWatching);
  const [latest, ...upNext] = continueWatching.items;

  return (
    <div
      ref={focusTarget}
      tabIndex={-1}
      className="@container flex min-w-0 flex-col gap-6 outline-none"
    >
      {continueWatching.status === 'failed' && <SectionFailed retry={continueWatching.retry} />}
      {latest && <Spotlight item={latest} onHide={hideItem} />}
      {children(upNext.length > 0 ? <UpNext items={upNext} onHide={hideItem} /> : null)}
    </div>
  );
}

/** The action that hides the items of Continue Watching. */
interface HideItem {
  /** The element that holds the items, which takes the keyboard's focus once one is hidden */
  focusTarget: RefObject<HTMLDivElement | null>;
  /** Hides the item, and tells the User once it's saved, or that it failed */
  hideItem: (item: ContinueWatchingItem) => void;
}

/** Returns the action that hides the items, in the spotlight and in Up next. */
function useHideItem({hide}: ContinueWatching): HideItem {
  const focusTarget = useRef<HTMLDivElement>(null);

  function hideItem(item: ContinueWatchingItem) {
    // The item leaves with its button, which would lose the keyboard's focus
    focusTarget.current?.focus({preventScroll: true});
    void hide(item).then(message => {
      if (message === null) {
        return;
      }
      if (message.isHidden) {
        toast.success(message.text);
      } else {
        toast.error(message.text);
      }
    });
  }

  return {focusTarget, hideItem};
}

/**
 * The latest item of Continue Watching on Home, as in the Phoenix app, on its backdrop from edge to
 * edge, which fades on the left and at the bottom so that the text stays readable. Without a
 * backdrop, its blurred poster.
 *
 * It shows the Content's backdrop, never an Episode's still, which could spoil it, as Up next does.
 */
function Spotlight({
  item,
  onHide,
}: {
  item: ContinueWatchingItem;
  onHide: (item: ContinueWatchingItem) => void;
}) {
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
          {timeLeft !== null && (
            <div className="flex items-center gap-related text-sm text-muted-foreground">
              {watched && (
                <span className="relative h-1 w-24 overflow-hidden rounded-full">
                  <WatchedPercentBar watched={watched} />
                </span>
              )}
              {timeLeft}
            </div>
          )}
        </div>
        <div className="flex items-start gap-related">
          <span className="flex min-w-48">
            <OfferButton offer={play} size="lg" />
          </span>
          <Button
            variant="overlay"
            size="lg"
            aria-label={t($ => $.core.home.hideContent, {title: content.title})}
            onClick={() => {
              onHide(item);
            }}
          >
            <EyeOffIcon />
            {t($ => $.core.home.hide)}
          </Button>
        </div>
      </div>
    </section>
  );
}

/** The items of Continue Watching after the latest, in a row that scrolls sideways. */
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
        <PlayPicture content={content} play={play} detailsId={detailsId} />
        {watched && (
          // Lets clicks through to the picture under it
          <span className="pointer-events-none absolute inset-0 overflow-hidden rounded-card">
            <WatchedPercentBar watched={watched} />
          </span>
        )}
        <Button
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
 * The picture that plays the item. Disabled while what the User watches next isn't in the Library,
 * which the card's details say.
 */
function PlayPicture({
  content,
  play,
  detailsId,
}: {
  content: ContinueWatchingContent;
  play: PlayOffer;
  /** The ID of the card's details */
  detailsId: string;
}) {
  /** Returns the picture as a button, which `onPress` enables. */
  const picture = (onPress?: () => void, isLoading = false) => (
    <button
      type="button"
      aria-label={play.labelWithTitle}
      aria-describedby={detailsId}
      aria-busy={isLoading}
      disabled={onPress === undefined}
      onClick={onPress}
      className="group/play relative block w-full overflow-hidden rounded-card aria-busy:cursor-progress"
    >
      <ContentPicture content={content} />
      <span
        aria-hidden="true"
        className="absolute inset-0 m-auto grid size-control-lg place-items-center rounded-full bg-black/60 text-white transition-colors group-disabled/play:text-white/40 group-not-disabled/play:group-hover/play:bg-primary group-not-disabled/play:group-hover/play:text-primary-foreground"
      >
        {isLoading ? (
          <LoaderCircleIcon className="size-icon-lg motion-safe:animate-spin" />
        ) : (
          <PlayIcon className="size-icon-lg" />
        )}
      </span>
    </button>
  );

  return play.mediaId === null ? (
    picture()
  ) : (
    <PlayButton mediaId={play.mediaId} render={({press, isLoading}) => picture(press, isLoading)} />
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
