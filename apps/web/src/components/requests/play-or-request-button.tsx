import type {LibraryOffer} from '@watchclub/core/contents/play-state';
import {
  type OfferAction,
  type RequestableContent,
  type RequestedOffer,
  type RequestOffer,
  usePlayOrRequest,
} from '@watchclub/core/requests/requests';
import {cn} from 'cn';
import {DownloadIcon, FileDownIcon, LoaderCircleIcon, PlayIcon} from 'lucide-react';
import {useId} from 'react';
import {toast} from 'sonner';
import {DownloadButton} from '@/components/library/download-button';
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
  /** Whether there's room under it to say why Play is disabled, which the tooltip says elsewhere */
  hasRoomForMessage: boolean;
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
    hasRoomForMessage: true,
    button: {size: 'lg', className: 'w-full'},
    frameClassName: 'w-full rounded-control',
    progressClassName: 'h-control-lg w-full rounded-control px-cluster text-base',
  },
  default: {
    isRound: false,
    hasRoomForMessage: false,
    button: {size: 'default'},
    frameClassName: 'rounded-control',
    progressClassName: 'h-control-md rounded-control px-group text-sm',
  },
  icon: {
    isRound: true,
    hasRoomForMessage: false,
    button: {size: 'icon', className: 'rounded-full!'},
    frameClassName: 'rounded-full',
    progressClassName: 'size-control-md',
  },
  poster: {
    isRound: true,
    hasRoomForMessage: false,
    button: {size: 'icon-lg', className: 'rounded-full!'},
    frameClassName: 'rounded-full shadow-overlay',
    progressClassName: 'size-control-lg shadow-overlay',
  },
};

/**
 * A Content's main action, as in the Phoenix app: Play once it's in the Library, or Download for a
 * Book, Request while the User can request it, or how far the Content Request they follow got, in
 * Play's spot. Play is disabled while the Episode they watch next is missing, which it says.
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
 * The button that plays, downloads or requests the Content, disabled while it can't, which it says:
 * while the app loads what the Content offers, and for an Episode that isn't in the Library.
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
    const MediaButton = offer.kind === 'download' ? DownloadButton : PlayButton;
    return (
      <MediaButton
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
  /** Whether it's finding out what to play or download */
  isLoading?: boolean;
}) {
  const look = LOOKS_BY_SIZE[size];
  const messageId = useId();

  const message = offer.kind === 'play' ? offer.missingMessage : null;
  const button = (
    // Solid only while disabled, so a backdrop doesn't show through and an enabled button has no
    // dark ring. It has the tooltip, as a disabled button gets no pointer
    <span
      title={message ?? undefined}
      className={cn('flex has-disabled:bg-background', look.frameClassName)}
    >
      <Button
        aria-describedby={message === null ? undefined : messageId}
        aria-busy={isLoading}
        disabled={onPress === null}
        onClick={() => {
          onPress?.();
        }}
        {...look.button}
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
    </span>
  );
  if (message === null) {
    return button;
  }
  return (
    <span
      className={cn('flex flex-col items-center gap-related', look.hasRoomForMessage && 'w-full')}
    >
      {button}
      <span
        id={messageId}
        className={look.hasRoomForMessage ? 'text-center text-sm text-muted-foreground' : 'sr-only'}
      >
        {message}
      </span>
    </span>
  );
}

/** Play, Download or Request, in one icon: a Book downloads as a file, unlike a request. */
function ActionIcon({offer}: {offer: LibraryOffer | RequestOffer}) {
  switch (offer.kind) {
    case 'play':
      return <PlayIcon />;
    case 'download':
      return <FileDownIcon />;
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
 * How far the Content Request got, in a ring: its percentage while a Source downloads it, full
 * once it's almost ready, and empty while it has none. Once it's stuck, its icon in a grey circle
 * instead, which the tooltip explains, as in the Phoenix app.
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
