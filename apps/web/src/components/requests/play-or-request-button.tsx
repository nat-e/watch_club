import {Link} from '@tanstack/react-router';
import {
  type OfferAction,
  type PlayOffer,
  type PlayOrRequest,
  type RequestableContent,
  type RequestedOffer,
  type RequestOffer,
  usePlayOrRequest,
} from '@watchclub/core/requests/requests';
import {cn} from 'cn';
import {BookOpenIcon, DownloadIcon, PlayIcon} from 'lucide-react';
import {toast} from 'sonner';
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
    button: {size: 'lg', className: 'w-full'},
    frameClassName: 'rounded-control',
    progressClassName: 'h-control-lg w-full rounded-control px-cluster text-base',
  },
  default: {
    isRound: false,
    button: {size: 'default'},
    frameClassName: 'rounded-control',
    progressClassName: 'h-control-md rounded-control px-group text-sm',
  },
  icon: {
    isRound: true,
    button: {size: 'icon', className: 'rounded-full!'},
    frameClassName: 'rounded-full has-disabled:bg-background',
    progressClassName: 'size-control-md',
  },
  poster: {
    isRound: true,
    button: {size: 'icon-lg', className: 'rounded-full!'},
    frameClassName: 'rounded-full shadow-overlay has-disabled:bg-background',
    progressClassName: 'size-control-lg shadow-overlay',
  },
};

/**
 * A Content's main action, as in the Phoenix app: Play once it's in the Library, or Read for a
 * Book, disabled until Users can play or read it, Request while the User can request it, or how
 * far the Content Request they follow got, in Play's spot.
 */
export function PlayOrRequestButton({
  content,
  size = 'lg',
}: {
  content: RequestableContent;
  size?: PlayOrRequestSize;
}) {
  const offer = usePlayOrRequest(content);
  const look = LOOKS_BY_SIZE[size];

  if (offer.kind === 'requested') {
    return <RequestProgress offer={offer} look={look} />;
  }
  if (offer.kind === 'play') {
    return <PlayButton offer={offer} content={content} look={look} />;
  }
  // Nothing to do while the app loads what the Content offers, and for what nobody can request
  const {action} = offer;
  return (
    // On a solid shape, so a poster doesn't show through the button while it's disabled
    <span className={cn('flex', look.frameClassName)}>
      <Button
        {...look.button}
        {...labelProps(offer, look.isRound)}
        disabled={action === null}
        onClick={
          action === null
            ? undefined
            : () => {
                sendRequest(action);
              }
        }
      >
        <ActionIcon offer={offer} content={content} />
        {!look.isRound && offer.label}
      </Button>
    </span>
  );
}

/**
 * Play, which opens the Player on the Media the API names, or Read for a Book. It shows as
 * disabled while nothing plays yet, such as for a Book, which Users can't read yet.
 */
function PlayButton({
  offer,
  content,
  look,
}: {
  offer: PlayOffer;
  content: RequestableContent;
  look: PlayOrRequestLook;
}) {
  const {mediaId} = offer;
  return (
    // On a solid shape, so a poster doesn't show through the button while it's disabled
    <span className={cn('flex', look.frameClassName)}>
      <Button
        {...look.button}
        {...labelProps(offer, look.isRound)}
        emphasis={!look.isRound}
        disabled={mediaId === null}
        render={mediaId === null ? undefined : <Link to="/watch/$id" params={{id: mediaId}} />}
      >
        <ActionIcon offer={offer} content={content} />
        {!look.isRound && offer.label}
      </Button>
    </span>
  );
}

/** Play, Read or Request, in one icon. */
function ActionIcon({offer, content}: {offer: PlayOrRequest; content: RequestableContent}) {
  if (offer.kind !== 'play') {
    return <DownloadIcon />;
  }
  return content.content_type === 'book' ? <BookOpenIcon /> : <PlayIcon />;
}

/** A circle shows only its icon: its label goes to screen readers, and its action to the tooltip. */
function labelProps(offer: PlayOffer | RequestOffer, isRound: boolean) {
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
