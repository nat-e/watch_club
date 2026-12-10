import {useMutation, useQuery} from '@tanstack/react-query';
import {Link} from '@tanstack/react-router';
import type {Content, ContentRequestStatus, RecommendedContent} from '@watchclub/api';
import {usePlayLabel} from '@watchclub/core/contents/content';
import {mediaQuery} from '@watchclub/core/contents/media';
import {mediaToPlay} from '@watchclub/core/playback/player';
import {
  availabilityQuery,
  contentRequestMutation,
  downloadedPercent,
  useRequestSentMessage,
  useRequestStatusWords,
} from '@watchclub/core/requests/requests';
import {cn} from 'cn';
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
export function PlayOrRequestButton({
  content,
  size = 'lg',
}: {
  content: Content | RecommendedContent;
  /**
   * `lg`: large, as wide as its place, as on the Content's page. `default`: the size of a button
   * in a bar. `icon`: a circle with only the icon, where a label would squeeze the bar
   */
  size?: 'lg' | 'default' | 'icon';
}) {
  const {t} = useTranslation('core');
  const {data: availability} = useQuery(availabilityQuery(content.id));
  // The Media to play, which only a Content in the Library has
  const {data: media} = useQuery({
    ...mediaQuery(content.id),
    enabled: availability?.kind === 'in_library' && content.content_type !== 'book',
  });
  const request = useMutation(contentRequestMutation);
  const playLabel = usePlayLabel(content.content_type);
  const requestSentMessage = useRequestSentMessage(content.title, content.content_type);
  const requestLabel = t($ => $.core.contents.request);
  const buttonProps = BUTTON_PROPS[size];
  // A circle has only its icon: its label goes to screen readers and the tooltip
  const labelOfIcon = (label: string) =>
    size === 'icon' ? {'aria-label': label, title: label} : {};

  switch (availability?.kind) {
    case 'requested':
      return <RequestProgress title={content.title} status={availability.status} size={size} />;
    case 'in_library': {
      // Reading a Book isn't built yet, and a Content whose Media are still loading can't play
      const toPlay = media === undefined ? undefined : mediaToPlay(media);
      if (content.content_type === 'book' || toPlay === undefined) {
        return (
          <Button {...buttonProps} {...labelOfIcon(playLabel)} emphasis disabled>
            {content.content_type === 'book' ? <BookOpenIcon /> : <PlayIcon />}
            {size !== 'icon' && playLabel}
          </Button>
        );
      }
      return (
        <Button
          {...buttonProps}
          {...labelOfIcon(playLabel)}
          emphasis
          render={<Link to="/watch/$id" params={{id: toPlay.id}} />}
        >
          <PlayIcon />
          {size !== 'icon' && playLabel}
        </Button>
      );
    }
    case 'requestable':
      return (
        <Button
          {...buttonProps}
          {...labelOfIcon(requestLabel)}
          disabled={request.isPending}
          onClick={() => {
            request.mutate(content.id, {
              onSuccess: () => {
                toast.success(requestSentMessage);
              },
              onError: () => {
                toast.error(t($ => $.core.contents.requestFailed));
              },
            });
          }}
        >
          <DownloadIcon />
          {size !== 'icon' && requestLabel}
        </Button>
      );
    case 'unrequestable':
    case undefined:
      return (
        <Button {...buttonProps} {...labelOfIcon(requestLabel)} disabled>
          <DownloadIcon />
          {size !== 'icon' && requestLabel}
        </Button>
      );
  }
}

/** The button's size and shape at each of the action's sizes. */
const BUTTON_PROPS = {
  lg: {size: 'lg', className: 'w-full'},
  default: {size: 'default'},
  icon: {size: 'icon', className: 'rounded-full'},
} as const;

/**
 * How far the Content Request got, in Play's spot and shaped like it, but quiet and not clickable:
 * its words over a pink fill from the left, its percentage while it downloads and full once it's
 * almost ready.
 */
function RequestProgress({
  title,
  status,
  size,
}: {
  title: string;
  status: ContentRequestStatus;
  size: 'lg' | 'default' | 'icon';
}) {
  const {t} = useTranslation('core');
  const statusWords = useRequestStatusWords();
  const words = statusWords(status);
  const percent = status.kind === 'importing' ? 100 : downloadedPercent(status);
  const label = t($ => $.core.contents.requestStatus, {title, status: words});
  return (
    <div
      role="img"
      aria-label={label}
      title={size === 'icon' ? label : undefined}
      className={cn(
        'relative flex items-center justify-center overflow-hidden border border-primary-border bg-primary-subtle font-semibold text-foreground',
        size === 'lg' && 'h-control-lg w-full rounded-control px-cluster text-base',
        size === 'default' && 'h-control-md rounded-control px-group text-sm',
        size === 'icon' && 'size-control-md shrink-0 rounded-full',
      )}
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
        {size !== 'icon' && <span className="truncate">{words}</span>}
      </span>
    </div>
  );
}
