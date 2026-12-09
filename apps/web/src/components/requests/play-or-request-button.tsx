import {useMutation, useQuery} from '@tanstack/react-query';
import type {Content, ContentRequestStatus, RecommendedContent} from '@watchclub/api';
import {usePlayLabel} from '@watchclub/core/contents/content';
import {
  availabilityQuery,
  contentRequestMutation,
  downloadedPercent,
  useRequestStatusWords,
} from '@watchclub/core/requests/requests';
import {BookOpenIcon, DownloadIcon, PlayIcon} from 'lucide-react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {RequestStatusIcon} from '@/components/requests/request-status';
import {Button} from '@/components/ui/button';

/**
 * A Content's main action on its page and in its Conversations, as in the Phoenix app: Play once
 * it's in the Library, or Read for a Book, disabled until Users can play or read it, Request while
 * the User can request it, or the status of the Content Request they follow in Play's spot. Request
 * stays disabled while it loads, and for the Content Types that can't be requested yet.
 */
export function PlayOrRequestButton({content}: {content: Content | RecommendedContent}) {
  const {t} = useTranslation('core');
  const {data: availability} = useQuery(availabilityQuery(content.id));
  const request = useMutation(contentRequestMutation);
  const playLabel = usePlayLabel(content.content_type);

  switch (availability?.kind) {
    case 'requested':
      return <RequestProgress title={content.title} status={availability.status} />;
    case 'in_library':
      return (
        <Button size="lg" emphasis disabled className="w-full">
          {content.content_type === 'book' ? <BookOpenIcon /> : <PlayIcon />}
          {playLabel}
        </Button>
      );
    case 'requestable':
      return (
        <Button
          size="lg"
          disabled={request.isPending}
          className="w-full"
          onClick={() => {
            request.mutate(content.id, {
              onSuccess: () => {
                toast.success(t($ => $.core.contents.requestSent, {title: content.title}));
              },
              onError: () => {
                toast.error(t($ => $.core.contents.requestFailed));
              },
            });
          }}
        >
          <DownloadIcon />
          {t($ => $.core.contents.request)}
        </Button>
      );
    case 'unrequestable':
    case undefined:
      return (
        <Button size="lg" disabled className="w-full">
          <DownloadIcon />
          {t($ => $.core.contents.request)}
        </Button>
      );
  }
}

/**
 * How far the Content Request got, in Play's spot and shaped like it, but quiet and not clickable:
 * its words over a pink fill from the left, its percentage while it downloads and full once it's
 * almost ready.
 */
function RequestProgress({title, status}: {title: string; status: ContentRequestStatus}) {
  const {t} = useTranslation('core');
  const statusWords = useRequestStatusWords();
  const words = statusWords(status);
  const percent = status.kind === 'importing' ? 100 : downloadedPercent(status);
  return (
    <div
      role="img"
      aria-label={t($ => $.core.contents.requestStatus, {title, status: words})}
      className="relative flex h-control-lg w-full items-center justify-center overflow-hidden rounded-control border border-primary-border bg-primary-subtle px-cluster text-base font-semibold text-foreground"
    >
      {percent !== null && (
        <span
          aria-hidden="true"
          className="absolute inset-y-0 left-0 bg-primary-ring transition-[width]"
          style={{width: `${percent}%`}}
        />
      )}
      <span className="relative flex min-w-0 items-center gap-related">
        <RequestStatusIcon
          status={status}
          className={status.kind === 'failed' ? 'size-icon' : 'size-icon text-foreground!'}
        />
        <span className="truncate">{words}</span>
      </span>
    </div>
  );
}
