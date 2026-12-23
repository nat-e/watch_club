import type {Content} from '@watchclub/api';
import {useWatchers, type WatcherCard} from '@watchclub/core/watch-progress/watch-progress';
import {useId} from 'react';
import {useTranslation} from 'react-i18next';
import {UserAvatar} from '@/components/accounts/user-avatar';
import {WatchBadgeIcon} from '@/components/contents/watch-badge-icon';
import {ScrollRow} from '@/components/scroll-row';

/**
 * The Content's Watchers, on its page, as in the Phoenix app: the last watched first, in a row that
 * scrolls sideways. Nothing until they load, or when that fails.
 */
export function WatchersSection({content}: {content: Content}) {
  const {t} = useTranslation('core');
  const headingId = useId();
  const {heading, watchers} = useWatchers(content);
  if (watchers === null) {
    return null;
  }

  return (
    <section aria-labelledby={headingId} className="flex min-w-0 flex-col gap-4">
      <h2 id={headingId} className="font-heading text-xl font-semibold">
        {heading}
      </h2>
      {watchers.length === 0 ? (
        <p className="text-sm text-muted-foreground">{t($ => $.core.watchProgress.nobodyYet)}</p>
      ) : (
        <ScrollRow list>
          {watchers.map(watcher => (
            <WatcherTile key={watcher.user.id} {...watcher} />
          ))}
        </ScrollRow>
      )}
    </section>
  );
}

/** A Watcher: their avatar with its badge, their name, whether they finished it, and when. */
function WatcherTile({user, name, badge, lastWatched}: WatcherCard) {
  return (
    <li className="flex w-24 flex-col items-center gap-2">
      {/* Outside the avatar, which clips what's inside it. The text below says what the badge does */}
      <span className="relative">
        <UserAvatar user={user} size="lg" />
        <span
          aria-hidden="true"
          className="absolute -right-tight -bottom-tight grid size-icon place-items-center rounded-full bg-card ring-2 ring-background"
        >
          <WatchBadgeIcon isWatched={badge.isWatched} className="size-3" />
        </span>
      </span>
      <span className="flex w-full flex-col text-center">
        <span className="line-clamp-2 text-sm font-semibold wrap-anywhere">{name}</span>
        <span className="text-xs text-muted-foreground">{badge.label}</span>
        <span className="text-xs text-subtle-foreground">{lastWatched}</span>
      </span>
    </li>
  );
}
