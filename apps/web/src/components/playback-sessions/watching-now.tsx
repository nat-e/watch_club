import {Link} from '@tanstack/react-router';
import type {WatchingNowRow} from '@watchclub/core/playback-sessions/watching-now';
import {useId} from 'react';
import {useTranslation} from 'react-i18next';
import {UserAvatar} from '@/components/accounts/user-avatar';
import {contentLink} from '@/components/contents/content-page';
import {Poster} from '@/components/contents/poster';

/**
 * The other Users Watching Now on Home, as in the Phoenix app: a row each, which opens what they
 * watch. Nothing when there are none.
 */
export function WatchingNowSection({rows}: {rows: readonly WatchingNowRow[]}) {
  const {t} = useTranslation('core');
  const headingId = useId();
  if (rows.length === 0) {
    return null;
  }

  return (
    <section aria-labelledby={headingId} className="flex min-w-0 flex-col gap-2">
      <h2 id={headingId} className="font-heading text-xl font-semibold">
        {t($ => $.core.home.watchingNow)}
      </h2>
      <ul className="flex flex-col">
        {rows.map(row => (
          <li key={row.user.id}>
            <WatcherRow {...row} />
          </li>
        ))}
      </ul>
    </section>
  );
}

/** A User Watching Now: their avatar with a dot, what they watch, their name, and its poster. */
function WatcherRow({user, content, details}: WatchingNowRow) {
  return (
    <Link
      {...contentLink(content)}
      // Its text lines up with the heading's, and its hover goes past it
      className="-mx-related flex items-center gap-group rounded-card p-related transition-colors hover:bg-accent"
    >
      {/* Outside the avatar, which clips what's inside it */}
      <span className="relative shrink-0">
        <UserAvatar user={user} size="lg" />
        <span
          aria-hidden="true"
          className="absolute -right-0.5 -bottom-0.5 size-3 rounded-full bg-highlight ring-2 ring-background"
        />
      </span>
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="truncate font-semibold">{content.title}</span>
        <span className="truncate text-sm text-muted-foreground">{details}</span>
      </span>
      <Poster image={content.poster} width={40} className="w-10" />
    </Link>
  );
}
