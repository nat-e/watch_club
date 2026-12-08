import type {ContentRequestStatus} from '@watchclub/api';
import {downloadedPercent, useRequestStatusWords} from '@watchclub/core/requests/requests';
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
 * A Content Request Status: its icon and words, such as "52% downloaded", with a bar of how much is
 * done while a Source downloads it. The icon stands out while the download moves, and warns when
 * it's stuck.
 */
export function RequestStatus({
  status,
  className,
}: {
  status: ContentRequestStatus;
  className?: string;
}) {
  const statusWords = useRequestStatusWords();
  const words = statusWords(status);
  const percent = downloadedPercent(status);
  const Icon = STATUS_ICONS[status.kind];
  return (
    <span className={cn('flex min-w-0 flex-col gap-1.5', className)}>
      <span className="flex items-center gap-2 text-sm">
        <Icon
          className={cn(
            'size-4 shrink-0 text-muted-foreground',
            (status.kind === 'downloading' || status.kind === 'importing') && 'text-primary',
            status.kind === 'failed' && 'text-destructive',
          )}
        />
        <span className="truncate">{words}</span>
      </span>
      {percent !== null && <Progress value={percent} aria-label={words} />}
    </span>
  );
}
