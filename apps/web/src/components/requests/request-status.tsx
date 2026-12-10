import type {ContentRequestStatus, RequestOnTheWay} from '@watchclub/api';
import {downloadedPercent, useRequestOnTheWayWords} from '@watchclub/core/requests/requests';
import {cn} from 'cn';
import * as icons from 'lucide-react';
import {Progress} from '@/components/ui/progress';

const STATUS_ICONS: Record<ContentRequestStatus['kind'], icons.LucideIcon> = {
  searching: icons.SearchIcon,
  // biome-ignore lint/style/useNamingConvention: the API's statuses are snake_case
  not_found: icons.SearchXIcon,
  // biome-ignore lint/style/useNamingConvention: the API's statuses are snake_case
  not_released: icons.CalendarIcon,
  downloading: icons.DownloadIcon,
  importing: icons.DownloadIcon,
  failed: icons.CircleAlertIcon,
  completed: icons.CircleCheckIcon,
};

/**
 * The icon of a Content Request Status, in its color, as in the Phoenix app: purple while a Source
 * downloads it, red when it's stuck, and quiet otherwise. `className` sets its size, and a color
 * with a trailing `!` to replace its own.
 */
export function RequestStatusIcon({
  status,
  className = 'size-icon-sm',
}: {
  status: ContentRequestStatus;
  className?: string;
}) {
  const Icon = STATUS_ICONS[status.kind];
  return (
    <Icon
      aria-hidden="true"
      className={cn(
        'shrink-0 text-subtle-foreground',
        (status.kind === 'downloading' || status.kind === 'importing') && 'text-highlight',
        status.kind === 'failed' && 'text-destructive',
        className,
      )}
    />
  );
}

/**
 * The status of a Content Request on the way, as My Requests shows it: its icon and words, such as
 * "52% downloaded" or "3 of 10 episodes ready", with a bar under them while a Source downloads it.
 */
export function RequestStatus({
  request,
  instanceAdministrator,
}: {
  request: RequestOnTheWay;
  /** The Instance Administrator's Username, whom the words name when the download is stuck */
  instanceAdministrator: string;
}) {
  const onTheWayWords = useRequestOnTheWayWords();
  const words = onTheWayWords(request, instanceAdministrator);
  const {status} = request;
  const percent = downloadedPercent(status);
  return (
    <span className="flex min-w-0 flex-col">
      <span className="flex gap-tight text-sm text-muted-foreground">
        <span className="flex h-lh shrink-0 items-center">
          <RequestStatusIcon status={status} />
        </span>
        {words}
      </span>
      {percent !== null && (
        <Progress value={percent} aria-label={words} className="mt-related max-w-48" />
      )}
    </span>
  );
}
