import type {LibraryOffer} from '@watchclub/core/contents/play-state';
import {
  type OfferAction,
  type RequestableContent,
  type RequestedOffer,
  type RequestOffer,
  usePlayOrRequest,
} from '@watchclub/core/requests/requests';
import {cn} from 'cn';
import {BookOpenIcon, DownloadIcon, LoaderCircleIcon, PlayIcon} from 'lucide-react';
import {useId} from 'react';
import {toast} from 'sonner';
import {ReadButton} from '@/components/kindles/read-button';
import {PlayButton} from '@/components/playback/play-button';
import {RequestStatusIcon} from '@/components/requests/request-status';
import {Button} from '@/components/ui/button';

/**
 * How wide a Play or Request button shows. `lg`: as wide as its place, as on the Content's page.
 * `default`: the size of a button in a bar. `icon`: a circle with only the icon, where a label
 * would squeeze the bar. `poster`: a larger circle, over a poster.
 */
type PlayOrRequestSize = 'lg' | 'default' | 'icon' | 'poster';

/** How a Play or Request button shows at one size, in its three shapes. */
interface PlayOrRequestLook {
  /** Whether it's a circle with only its icon, whose label goes to screen readers */
  isRound: boolean;
  /** Whether it's as wide as its place */
  isFullWidth: boolean;
  /** Whether there's room under it to say why Play is disabled, which the tooltip says elsewhere */
  hasRoomForReason: boolean;
  /** What the button itself takes */
  button: {size: 'lg' | 'default' | 'icon' | 'icon-lg'; className?: string};
  /** The shape behind it, which keeps a poster from showing through a disabled button */
  frameClassName: string;
  /** The shape of the Content Request's progress, which takes the button's spot */
  progressClassName: string;
}

/** Everything each size decides, read once, so no other place asks which size it is. */
const LOOKS_BY_SIZE: Record<PlayOrRequestSize, PlayOrRequestLook> = {
  lg: {
    isRound: false,
    isFullWidth: true,
    hasRoomForReason: true,
    button: {size: 'lg'},
    frameClassName: 'rounded-control',
    progressClassName: 'h-control-lg rounded-control px-cluster text-base',
  },
  default: {
    isRound: false,
    isFullWidth: false,
    hasRoomForReason: false,
    button: {size: 'default'},
    frameClassName: 'rounded-control',
    progressClassName: 'h-control-md rounded-control px-group text-sm',
  },
  icon: {
    isRound: true,
    isFullWidth: false,
    hasRoomForReason: false,
    button: {size: 'icon', className: 'rounded-full!'},
    frameClassName: 'rounded-full',
    progressClassName: 'size-control-md',
  },
  poster: {
    isRound: true,
    isFullWidth: false,
    hasRoomForReason: false,
    button: {size: 'icon-lg', className: 'rounded-full!'},
    frameClassName: 'rounded-full shadow-overlay',
    progressClassName: 'size-control-lg shadow-overlay',
  },
};

/**
 * A Content's main action: Play once it's in the Library, or Read for a Book, Request while the User
 * can request it, or how far the Content Request they follow got, in Play's spot. It says why
 * it's disabled: the Episode they watch next is missing, or no Source can download the Content.
 */
export function PlayOrRequestButton({
  content,
  size = 'lg',
}: {
  content: RequestableContent;
  size?: PlayOrRequestSize;
}) {
  const offer = usePlayOrRequest(content);
  return offer.kind === 'requested' ? (
    <RequestProgress offer={offer} look={LOOKS_BY_SIZE[size]} />
  ) : (
    <OfferButton offer={offer} size={size} />
  );
}

/**
 * The button that plays, reads or requests the Content, disabled while it can't, which it says:
 * while the app loads what the Content offers, for an Episode that isn't in the Library, and for a
 * Content that no Source can download.
 */
export function OfferButton({
  offer,
  size,
}: {
  offer: LibraryOffer | RequestOffer;
  size: PlayOrRequestSize;
}) {
  if (offer.kind !== 'request') {
    const {mediaId} = offer;
    if (mediaId === null) {
      return <OfferButtonLook offer={offer} size={size} onPress={null} />;
    }
    if (offer.kind === 'read') {
      return (
        <ReadButton
          mediaId={mediaId}
          title={offer.title}
          render={press => <OfferButtonLook offer={offer} size={size} onPress={press} />}
        />
      );
    }
    return (
      <PlayButton
        mediaId={mediaId}
        render={({press, isLoading}) => (
          <OfferButtonLook offer={offer} size={size} onPress={press} isLoading={isLoading} />
        )}
      />
    );
  }

  const {action} = offer;
  return (
    <OfferButtonLook
      offer={offer}
      size={size}
      onPress={
        action &&
        (() => {
          sendRequest(action);
        })
      }
    />
  );
}

/** The button itself, with the reason that it's disabled, if any. */
function OfferButtonLook({
  offer,
  size,
  onPress,
  isLoading = false,
}: {
  offer: LibraryOffer | RequestOffer;
  size: PlayOrRequestSize;
  /** Null disables it */
  onPress: (() => void) | null;
  /** Whether it's finding out what to play */
  isLoading?: boolean;
}) {
  const look = LOOKS_BY_SIZE[size];
  const reasonId = useId();

  const {disabledReason} = offer;
  // Only the tooltip says why the User can't request the Content
  const showsReason = disabledReason !== null && look.hasRoomForReason && offer.kind === 'play';
  const reason = disabledReason !== null && (
    <span
      id={reasonId}
      className={showsReason ? 'text-center text-sm text-muted-foreground' : 'sr-only'}
    >
      {disabledReason}
    </span>
  );
  const button = (
    // Solid only while disabled, so a backdrop doesn't show through and an enabled button has no
    // dark ring. It has the tooltip, as a disabled button gets no pointer
    <span
      title={disabledReason ?? undefined}
      className={cn(
        'flex has-disabled:bg-background',
        look.isFullWidth && 'w-full',
        look.frameClassName,
      )}
    >
      <Button
        aria-describedby={disabledReason === null ? undefined : reasonId}
        aria-busy={isLoading}
        disabled={onPress === null}
        onClick={() => {
          onPress?.();
        }}
        size={look.button.size}
        className={cn(look.isFullWidth && 'w-full', look.button.className)}
        {...labelProps(offer, look.isRound)}
        emphasis={offer.kind !== 'request' && !look.isRound}
      >
        {isLoading ? (
          <LoaderCircleIcon className="motion-safe:animate-spin" />
        ) : (
          <ActionIcon offer={offer} />
        )}
        {!look.isRound && offer.label}
      </Button>
      {!showsReason && reason}
    </span>
  );
  if (!showsReason) {
    return button;
  }
  return (
    <span className={cn('flex flex-col items-center gap-related', look.isFullWidth && 'w-full')}>
      {button}
      {reason}
    </span>
  );
}

/** Play, Read or Request, in one icon. */
function ActionIcon({offer}: {offer: LibraryOffer | RequestOffer}) {
  switch (offer.kind) {
    case 'play':
      return <PlayIcon />;
    case 'read':
      return <BookOpenIcon />;
    case 'request':
      return <DownloadIcon />;
  }
}

/** A circle shows only its icon: its label goes to screen readers, and its action to the tooltip. */
function labelProps(offer: LibraryOffer | RequestOffer, isRound: boolean) {
  return isRound ? {'aria-label': offer.labelWithTitle, title: offer.label} : {};
}

/** Requests the Content, and tells the User that it's on its way or that it failed. */
function sendRequest(requestContent: OfferAction): void {
  void requestContent().then(({isSent, text}) => {
    if (isSent) {
      toast.success(text);
    } else {
      toast.error(text);
    }
  });
}

/**
 * How far the Content Request got, in the button's spot: its words over a pink fill from the left
 * where the button is wide, and a ring around its icon where it's a circle.
 */
function RequestProgress({offer, look}: {offer: RequestedOffer; look: PlayOrRequestLook}) {
  if (look.isRound) {
    return <ProgressRing offer={offer} look={look} />;
  }
  return (
    <div
      role="img"
      aria-label={offer.labelWithTitle}
      className={cn(
        'relative flex items-center justify-center overflow-hidden border border-primary-border bg-primary-subtle font-semibold text-foreground',
        look.isFullWidth && 'w-full',
        look.progressClassName,
      )}
    >
      {offer.percent !== null && (
        <span
          aria-hidden="true"
          className="absolute inset-y-0 left-0 bg-primary-ring transition-[width]"
          style={{width: `${offer.percent}%`}}
        />
      )}
      <span className="relative flex min-w-0 items-center gap-related">
        <RequestStatusIcon
          status={offer.status}
          className={offer.status.kind === 'failed' ? 'size-icon' : 'size-icon text-foreground!'}
        />
        <span className="truncate">{offer.words}</span>
      </span>
    </div>
  );
}

/**
 * How far the Content Request got, in a ring: its percentage while a Source downloads it, full once
 * it's almost ready, and empty while it has none. Once it's stuck, its icon in a grey circle
 * instead, which the tooltip explains.
 */
function ProgressRing({offer, look}: {offer: RequestedOffer; look: PlayOrRequestLook}) {
  const {percent, percentText, status, isStuck} = offer;
  return (
    <div
      {...ringRole(offer)}
      title={offer.words}
      className={cn(
        'relative flex items-center justify-center rounded-full text-xs font-semibold text-foreground',
        look.progressClassName,
        isStuck ? 'bg-secondary' : 'bg-background/80',
      )}
    >
      {isStuck && <RequestStatusIcon status={status} className="size-icon" />}
      {!isStuck &&
        (percentText === null ? (
          <RequestStatusIcon status={status} className="size-icon-sm text-muted-foreground!" />
        ) : (
          <span aria-hidden="true">{percentText}</span>
        ))}
      {!isStuck && <RingTrack percent={percent} />}
    </div>
  );
}

/**
 * How the ring reads: a progress bar, or a picture once the Content Request is stuck and shows no
 * progress. Its words name it either way.
 */
function ringRole(offer: RequestedOffer) {
  const label = offer.labelWithTitle;
  return offer.isStuck
    ? ({role: 'img', 'aria-label': label} as const)
    : ({
        role: 'progressbar',
        'aria-label': label,
        'aria-valuenow': offer.percent ?? undefined,
      } as const);
}

/** The ring around the status: a grey circle, filled with pink up to the percentage. */
function RingTrack({percent}: {percent: number | null}) {
  return (
    <svg viewBox="0 0 48 48" aria-hidden="true" className="-rotate-90 absolute inset-0 size-full">
      <circle
        cx="24"
        cy="24"
        r="21"
        fill="none"
        stroke="currentColor"
        strokeWidth="3"
        className="text-input"
      />
      {/* Left out without a percentage: its round end would show as a dot */}
      {percent !== null && percent > 0 && (
        <circle
          cx="24"
          cy="24"
          r="21"
          fill="none"
          stroke="currentColor"
          strokeWidth="3"
          pathLength="100"
          strokeDasharray={`${percent} 100`}
          strokeLinecap="round"
          className="text-primary"
        />
      )}
    </svg>
  );
}
