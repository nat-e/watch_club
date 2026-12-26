import {useMutation} from '@tanstack/react-query';
import {Link} from '@tanstack/react-router';
import type {ReadyRequest, RequestedContent, RequestOnTheWay} from '@watchclub/api';
import {useReadyOffer} from '@watchclub/core/contents/play-state';
import {type MyRequestsScreen, stopNotificationsMutation} from '@watchclub/core/requests/requests';
import {ClapperboardIcon, DownloadIcon, XIcon} from 'lucide-react';
import {type RefObject, useEffect, useId, useRef, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {contentLink} from '@/components/contents/content-page';
import {Poster} from '@/components/contents/poster';
import {PosterCard} from '@/components/contents/poster-card';
import {OfferButton, PlayOrRequestButton} from '@/components/requests/play-or-request-button';
import {RequestStatus} from '@/components/requests/request-status';
import {ScrollRow} from '@/components/scroll-row';
import {Badge} from '@/components/ui/badge';
import {Button, buttonVariants} from '@/components/ui/button';
import {Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle} from '@/components/ui/empty';
import {Tooltip, TooltipContent, TooltipTrigger} from '@/components/ui/tooltip';

/**
 * My Requests' content once they load: those ready to watch, then those on the way, or what My
 * Requests is for while the User follows none. Once the User stops getting notified about one, the
 * focus goes to the On the way heading, or to this content when that section is gone.
 */
export function MyRequestsContent({myRequests}: {myRequests: MyRequestsScreen}) {
  const {t} = useTranslation('core');
  const content = useRef<HTMLDivElement>(null);
  const onTheWayHeading = useRef<HTMLHeadingElement>(null);
  // Here rather than in each row's button, whose row leaves before the mutation's callbacks run
  const stop = useMutation(stopNotificationsMutation);
  const [isFocusLost, setIsFocusLost] = useState(false);
  // Once the list without the row drew
  useEffect(() => {
    if (isFocusLost) {
      (onTheWayHeading.current ?? content.current)?.focus();
      setIsFocusLost(false);
    }
  }, [isFocusLost]);

  // Each call awaits its own result: the mutation's callbacks would only run for the last of two
  // Content Requests stopped at once
  const stopGettingNotified = async (contentId: string) => {
    try {
      await stop.mutateAsync(contentId);
      setIsFocusLost(true);
    } catch {
      toast.error(t($ => $.core.errors.somethingWentWrong));
    }
  };
  if (myRequests.status !== 'done') {
    return null;
  }

  const {ready, onTheWay} = myRequests;
  return (
    <div
      ref={content}
      tabIndex={-1}
      className="@container flex min-w-0 flex-col gap-section outline-none"
    >
      {ready.length === 0 && onTheWay.length === 0 && <NoRequests />}
      {ready.length > 0 && <ReadyToWatch requests={ready} />}
      {onTheWay.length > 0 && (
        <OnTheWay
          requests={onTheWay}
          heading={onTheWayHeading}
          stoppingContentId={stop.isPending ? stop.variables : undefined}
          onStop={stopGettingNotified}
        />
      )}
    </div>
  );
}

/**
 * The Completed Content Requests the User follows, as poster cards in a row that scrolls sideways,
 * with their Play or Request button, as in Browse. The Unseen ones lead, ringed, with a New badge.
 */
function ReadyToWatch({requests}: {requests: ReadyRequest[]}) {
  const {t} = useTranslation('core');
  const headingId = useId();
  return (
    <section aria-labelledby={headingId} className="flex min-w-0 flex-col gap-group">
      <h2 id={headingId} className="font-heading text-xl font-semibold">
        {t($ => $.core.myRequests.ready)}
      </h2>
      <ScrollRow list>
        {requests.map(request => (
          <li key={request.content.id} className="w-28 shrink-0 @3xl:w-36">
            <PosterCard
              content={request.content}
              width={144}
              isNew={request.is_unseen}
              actionButton={<PlayOrRequestButton content={request.content} size="poster" />}
            />
          </li>
        ))}
      </ScrollRow>
    </section>
  );
}

/**
 * The Content Requests the User follows that aren't Completed, with their status, and a button that
 * stops getting notified about each, which `onStop` does. The Unseen ones lead, with a New badge.
 */
function OnTheWay({
  requests,
  heading,
  stoppingContentId,
  onStop,
}: {
  requests: RequestOnTheWay[];
  heading: RefObject<HTMLHeadingElement | null>;
  /** The Content of the Content Request the User is stopping getting notified about, if any */
  stoppingContentId?: string;
  onStop: (contentId: string) => Promise<void>;
}) {
  const {t} = useTranslation('core');
  const headingId = useId();
  return (
    <section aria-labelledby={headingId} className="flex max-w-readable min-w-0 flex-col gap-group">
      <h2 id={headingId} ref={heading} tabIndex={-1} className="font-heading text-xl font-semibold">
        {t($ => $.core.myRequests.onTheWay)}
      </h2>
      <ul className="flex flex-col gap-cluster">
        {requests.map(request => (
          <li key={request.content.id} className="flex items-center gap-group">
            <OnTheWayPoster content={request.content} />
            <span className="flex min-w-0 flex-1 flex-col">
              <span className="flex min-w-0 items-center gap-related">
                <Link
                  {...contentLink(request.content)}
                  className="line-clamp-2 rounded-sm text-lg font-semibold hover:underline"
                >
                  {request.content.title}
                </Link>
                {request.is_unseen && (
                  <Badge variant="highlight" size="sm">
                    {t($ => $.core.myRequests.new)}
                  </Badge>
                )}
              </span>
              <RequestStatus request={request} />
            </span>
            <StopGettingNotifiedButton
              content={request.content}
              isStopping={stoppingContentId === request.content.id}
              onStop={onStop}
            />
          </li>
        ))}
      </ul>
    </section>
  );
}

/** The Content's poster, with Play over it once what the User watches next is in the Library, or Download for a Book. */
function OnTheWayPoster({content}: {content: RequestedContent}) {
  const offer = useReadyOffer(content);
  return (
    <div className="relative shrink-0">
      {/* The title's link leads to the same page, for keyboards and screen readers */}
      <Link {...contentLink(content)} tabIndex={-1} aria-hidden="true">
        <Poster image={content.poster} width={80} className="w-20" />
      </Link>
      {offer && (
        <div className="-translate-1/2 absolute top-1/2 left-1/2">
          <OfferButton offer={offer} size="poster" />
        </div>
      )}
    </div>
  );
}

/** The button that stops getting notified about a Content Request, which leaves My Requests. */
function StopGettingNotifiedButton({
  content,
  isStopping,
  onStop,
}: {
  content: RequestedContent;
  isStopping: boolean;
  onStop: (contentId: string) => Promise<void>;
}) {
  const {t} = useTranslation('core');
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Button
            variant="ghost"
            size="icon-sm"
            disabled={isStopping}
            aria-label={t($ => $.core.myRequests.stopGettingNotifiedAbout, {title: content.title})}
            className="pointer-coarse:size-touch-target"
            onClick={() => {
              void onStop(content.id);
            }}
          />
        }
      >
        <XIcon />
      </TooltipTrigger>
      <TooltipContent>{t($ => $.core.myRequests.stopGettingNotified)}</TooltipContent>
    </Tooltip>
  );
}

/** The empty state of My Requests: what it's for, and a link to Browse. */
function NoRequests() {
  const {t} = useTranslation('core');
  return (
    <Empty>
      <EmptyHeader>
        <EmptyMedia variant="icon">
          <DownloadIcon />
        </EmptyMedia>
        <EmptyTitle>{t($ => $.core.myRequests.emptyTitle)}</EmptyTitle>
        <EmptyDescription>{t($ => $.core.myRequests.emptyDescription)}</EmptyDescription>
      </EmptyHeader>
      <Link to="/browse" className={buttonVariants({variant: 'secondary'})}>
        <ClapperboardIcon />
        {t($ => $.core.myRequests.browse)}
      </Link>
    </Empty>
  );
}
