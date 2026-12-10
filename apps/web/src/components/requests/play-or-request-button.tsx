import {
  type PlayOffer,
  type PlayOrRequest,
  type RequestableContent,
  type RequestedOffer,
  type RequestMessage,
  type RequestOffer,
  usePlayOrRequest,
} from '@watchclub/core/requests/requests';
import {cn} from 'cn';
import {BookOpenIcon, DownloadIcon, PlayIcon} from 'lucide-react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {RequestStatusIcon} from '@/components/requests/request-status';
import {Button} from '@/components/ui/button';

/**
 * How wide a Play or Request button shows. `lg`: as wide as its place, as on the Content's page.
 * `default`: the size of a button in a bar. `icon`: a circle with only the icon, where a label
 * would squeeze the bar. `poster`: a larger circle, over a poster.
 */
type PlayOrRequestSize = 'lg' | 'default' | 'icon' | 'poster';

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
  const isRound = size === 'icon' || size === 'poster';

  if (offer.kind === 'requested') {
    return <RequestProgress offer={offer} size={size} />;
  }
  // Play stays disabled until Users can play Media
  const request = offer.kind === 'request' ? offer.request : null;
  return (
    // On a solid circle, so a poster doesn't show through the button while it's disabled
    <span
      className={cn(
        'flex',
        isRound ? 'rounded-full has-disabled:bg-background' : 'rounded-control',
        size === 'poster' && 'shadow-overlay',
      )}
    >
      <Button
        {...BUTTON_PROPS[size]}
        {...labelProps(offer, isRound)}
        emphasis={offer.kind === 'play' && !isRound}
        disabled={request === null}
        onClick={
          request === null
            ? undefined
            : () => {
                sendRequest(request);
              }
        }
      >
        <ActionIcon offer={offer} content={content} />
        {!isRound && offer.label}
      </Button>
    </span>
  );
}

/** The button's size and shape at each of the action's sizes. */
const BUTTON_PROPS = {
  lg: {size: 'lg', className: 'w-full'},
  default: {size: 'default'},
  icon: {size: 'icon', className: 'rounded-full!'},
  poster: {size: 'icon-lg', className: 'rounded-full!'},
} as const;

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
function sendRequest(request: () => Promise<RequestMessage>): void {
  void request().then(({isSent, text}) => {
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
function RequestProgress({offer, size}: {offer: RequestedOffer; size: PlayOrRequestSize}) {
  if (size === 'icon' || size === 'poster') {
    return <ProgressRing offer={offer} size={size} />;
  }
  return (
    <div
      role="img"
      aria-label={offer.labelWithTitle}
      className={cn(
        'relative flex items-center justify-center overflow-hidden border border-primary-border bg-primary-subtle font-semibold text-foreground',
        size === 'lg' && 'h-control-lg w-full rounded-control px-cluster text-base',
        size === 'default' && 'h-control-md rounded-control px-group text-sm',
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
function ProgressRing({offer, size}: {offer: RequestedOffer; size: 'icon' | 'poster'}) {
  const {t} = useTranslation('core');
  const {percent, status, isStuck} = offer;
  return (
    <div
      {...ringRole(offer)}
      title={offer.words}
      className={cn(
        'relative flex items-center justify-center rounded-full text-xs font-semibold text-foreground',
        size === 'poster' ? 'size-control-lg shadow-overlay' : 'size-control-md',
        isStuck ? 'bg-secondary' : 'bg-background/80',
      )}
    >
      {isStuck && <RequestStatusIcon status={status} className="size-icon" />}
      {!isStuck &&
        (status.kind === 'downloading' ? (
          <span aria-hidden="true">
            {t($ => $.core.contents.percent, {percent: status.percent})}
          </span>
        ) : (
          <RequestStatusIcon status={status} className="size-icon-sm text-muted-foreground!" />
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
