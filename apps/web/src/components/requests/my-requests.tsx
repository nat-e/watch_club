import {useMutation} from '@tanstack/react-query';
import {Link} from '@tanstack/react-router';
import type {RequestedContent, RequestOnTheWay} from '@watchclub/api';
import {type ReadyRequestItem, stopNotificationsMutation} from '@watchclub/core/requests/requests';
import {cn} from 'cn';
import {DownloadIcon, XIcon} from 'lucide-react';
import {type RefObject, useId, useRef} from 'react';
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
 * The Completed Content Requests the User follows, as posters in a row that scrolls sideways. Those
 * completed since they last opened My Requests lead, with a New badge.
 */
export function ReadyToWatch({requests}: {requests: ReadyRequestItem[]}) {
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
 * stops getting notified about each. Once one leaves, the focus goes to the section's heading.
 */
export function OnTheWay({requests}: {requests: RequestOnTheWay[]}) {
  const {t} = useTranslation('core');
  const headingId = useId();
  const heading = useRef<HTMLHeadingElement>(null);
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
              <Link
                {...contentLink(request.content)}
                className="truncate rounded-sm font-semibold outline-none hover:underline focus-visible:ring-3 focus-visible:ring-ring/50"
              >
                {request.content.title}
              </Link>
              <RequestStatus status={request.status} className="max-w-xs" />
            </span>
            <StopGettingNotifiedButton content={request.content} afterStop={heading} />
          </li>
        ))}
      </ul>
    </section>
  );
}

/**
 * The button that stops getting notified about a Content Request, which leaves My Requests, then
 * moves the focus to `afterStop`.
 */
function StopGettingNotifiedButton({
  content,
  afterStop,
}: {
  content: RequestedContent;
  afterStop: RefObject<HTMLElement | null>;
}) {
  const {t} = useTranslation('core');
  const stop = useMutation(stopNotificationsMutation);
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Button
            variant="ghost"
            size="icon"
            disabled={stop.isPending}
            aria-label={t($ => $.core.myRequests.stopGettingNotifiedAbout, {title: content.title})}
            onClick={() => {
              stop.mutate(content.id, {
                onSuccess: () => {
                  afterStop.current?.focus();
                },
                onError: () => {
                  toast.error(t($ => $.core.errors.somethingWentWrong));
                },
              });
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

/** What My Requests shows while the User follows no Content Request: what it's for, and Browse. */
export function NoRequests() {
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
