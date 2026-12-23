import {cn} from 'cn';
import {CheckIcon, ContrastIcon} from 'lucide-react';

/** The icon of a watch badge: a check once the User finished the Content, or a half circle until then. */
export function WatchBadgeIcon({
  isWatched,
  className,
}: {
  isWatched: boolean;
  /** Its size */
  className: string;
}) {
  return isWatched ? (
    <CheckIcon className={cn('text-success', className)} />
  ) : (
    <ContrastIcon className={cn('text-primary', className)} />
  );
}
