import {useMutation, useQuery} from '@tanstack/react-query';
import type {Content} from '@watchclub/api';
import {availabilityQuery, contentRequestMutation} from '@watchclub/core/requests/requests';
import {DownloadIcon, PlayIcon} from 'lucide-react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {RequestStatus} from '@/components/requests/request-status';
import {Button} from '@/components/ui/button';

const BUTTON_CLASS_NAME = 'h-12 w-full gap-2 bg-clip-border px-6 text-base';

/**
 * A Content's main action on its page: Play once it's in the Library, disabled until Users can play
 * it, Request while the User can request it, or the status of the Content Request they follow.
 * Request stays disabled while it loads, and for the Content Types that can't be requested yet.
 */
export function PlayOrRequestButton({content}: {content: Content}) {
  const {t} = useTranslation('core');
  const {data: availability} = useQuery(availabilityQuery(content.id));
  const request = useMutation(contentRequestMutation);

  switch (availability?.kind) {
    case 'requested':
      return (
        <span className="flex h-12 w-full items-center rounded-md border bg-secondary px-4">
          <RequestStatus status={availability.status} className="flex-1" />
        </span>
      );
    case 'in_library':
      return (
        <Button size="lg" disabled className={BUTTON_CLASS_NAME}>
          <PlayIcon className="size-5" />
          {t($ => $.core.contents.play)}
        </Button>
      );
    case 'requestable':
      return (
        <Button
          size="lg"
          disabled={request.isPending}
          className={BUTTON_CLASS_NAME}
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
          <DownloadIcon className="size-5" />
          {t($ => $.core.contents.request)}
        </Button>
      );
    case 'unrequestable':
    case undefined:
      return (
        <Button size="lg" disabled className={BUTTON_CLASS_NAME}>
          <DownloadIcon className="size-5" />
          {t($ => $.core.contents.request)}
        </Button>
      );
  }
}
