import {useMutation} from '@tanstack/react-query';
import {Link} from '@tanstack/react-router';
import type {RequestedContent} from '@watchclub/api';
import {
  type MyRequestsScreen,
  type OnTheWayItem,
  type ReadyRequestItem,
  stopNotificationsMutation,
} from '@watchclub/core/requests/requests';
import {cn} from 'cn';
import {DownloadIcon, XIcon} from 'lucide-react';
import {type RefObject, useEffect, useId, useRef, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {contentLink} from '@/components/contents/content-page';
import {Poster} from '@/components/contents/poster';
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
    <div ref={content} tabIndex={-1} className="flex min-w-0 flex-col gap-6 outline-none">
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
 * The Completed Content Requests the User follows, as posters in a row that scrolls sideways. Those
 * completed since they last opened My Requests lead, with a New badge.
 */
function ReadyToWatch({requests}: {requests: ReadyRequestItem[]}) {
  const {t} = useTranslation('core');
  const headingId = useId();
  return (
    <section aria-labelledby={headingId} className="flex min-w-0 flex-col gap-4">
      <h2 id={headingId} className="font-heading text-xl font-semibold">
        {t($ => $.core.myRequests.readyToWatch)}
      </h2>
      <ScrollRow list>
        {requests.map(({content, isNew}) => (
          <li key={content.id} className="w-36 shrink-0">
            <Link
              {...contentLink(content)}
              className="flex flex-col gap-2 rounded-lg outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
            >
              <span className="relative">
                <Poster
                  image={content.poster}
                  width={144}
                  className={cn('w-36', isNew && 'ring-2 ring-primary')}
                />
                {isNew && (
                  <Badge className="absolute top-2 left-2">{t($ => $.core.myRequests.new)}</Badge>
                )}
              </span>
              <span className="truncate text-sm font-medium">{content.title}</span>
            </Link>
          </li>
        ))}
      </ScrollRow>
    </section>
  );
}

/**
 * The Content Requests the User follows that aren't Completed, with their status, and a button that
 * stops getting notified about each, which `onStop` does. Those followed since they last opened My
 * Requests lead, with a New badge.
 */
function OnTheWay({
  requests,
  heading,
  stoppingContentId,
  onStop,
}: {
  requests: OnTheWayItem[];
  heading: RefObject<HTMLHeadingElement | null>;
  /** The Content of the Content Request the User is stopping getting notified about, if any */
  stoppingContentId?: string;
  onStop: (contentId: string) => Promise<void>;
}) {
  const {t} = useTranslation('core');
  const headingId = useId();
  return (
    <section aria-labelledby={headingId} className="flex min-w-0 flex-col gap-2">
      <h2
        id={headingId}
        ref={heading}
        tabIndex={-1}
        className="font-heading text-xl font-semibold outline-none"
      >
        {t($ => $.core.myRequests.onTheWay)}
      </h2>
      <ul className="flex flex-col divide-y">
        {requests.map(request => (
          <li key={request.content.id} className="flex items-center gap-4 py-3">
            {/* The title's link leads to the same page, for keyboards and screen readers */}
            <Link {...contentLink(request.content)} tabIndex={-1} aria-hidden="true">
              <Poster image={request.content.poster} width={48} className="w-12" />
            </Link>
            <span className="flex min-w-0 flex-1 flex-col gap-1.5">
              <span className="flex min-w-0 items-center gap-2">
                <Link
                  {...contentLink(request.content)}
                  className="truncate rounded-sm font-semibold outline-none hover:underline focus-visible:ring-3 focus-visible:ring-ring/50"
                >
                  {request.content.title}
                </Link>
                {request.isNew && <Badge>{t($ => $.core.myRequests.new)}</Badge>}
              </span>
              <RequestStatus status={request.status} className="max-w-xs" />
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
            size="icon"
            disabled={isStopping}
            aria-label={t($ => $.core.myRequests.stopGettingNotifiedAbout, {title: content.title})}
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
      <Link to="/browse" className={buttonVariants()}>
        {t($ => $.core.myRequests.browse)}
      </Link>
    </Empty>
  );
}
