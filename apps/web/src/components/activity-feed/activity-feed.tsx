import {Link} from '@tanstack/react-router';
import type {ActivityFeed, FeedEntryRow} from '@watchclub/core/activity-feed/activity-feed';
import {useId} from 'react';
import {Trans, useTranslation} from 'react-i18next';
import {UserAvatar} from '@/components/accounts/user-avatar';
import {contentLink} from '@/components/contents/content-page';
import {Poster} from '@/components/contents/poster';
import {SectionFailed} from '@/components/something-went-wrong';
import {Button} from '@/components/ui/button';

/**
 * The Activity Feed on Home, as in the Phoenix app: a line for each thing the Users did, the latest
 * first, then Show more. It doesn't load more as the User scrolls, so that they can reach the end of
 * Home. Nothing while the feed has nothing to show.
 */
export function ActivityFeedSection({feed}: {feed: ActivityFeed}) {
  const {t} = useTranslation('core');
  const headingId = useId();
  if (!feed.isVisible) {
    return null;
  }

  return (
    <section aria-labelledby={headingId} className="flex min-w-0 flex-col gap-4">
      <h2 id={headingId} className="font-heading text-xl font-semibold">
        {t($ => $.core.home.activity)}
      </h2>
      {feed.status === 'failed' && <SectionFailed retry={feed.retry} />}
      {feed.entries.length > 0 && (
        <ol className="flex flex-col gap-cluster">
          {feed.entries.map(entry => (
            <FeedEntry key={entry.id} entry={entry} />
          ))}
        </ol>
      )}
      {feed.hasMore && <ShowMore feed={feed} />}
    </section>
  );
}

/** An entry: who finished what, when, and the posters, which open the Contents. */
function FeedEntry({entry}: {entry: FeedEntryRow}) {
  return (
    <li className="flex gap-related">
      <UserAvatar user={entry.user} size="sm" />
      <div className="flex min-w-0 flex-1 flex-col gap-related">
        <div>
          <p className="text-sm wrap-anywhere text-muted-foreground">
            <FeedSentence entry={entry} />
          </p>
          <p className="text-xs text-subtle-foreground">{entry.time}</p>
        </div>
        <div className="flex gap-related">
          {entry.contents.map(content => (
            <Link
              key={content.id}
              {...contentLink(content)}
              aria-label={content.title}
              title={content.title}
              className="min-w-0 basis-12 rounded-lg transition-opacity hover:opacity-80"
            >
              <Poster image={content.poster} width={48} className="w-full" />
            </Link>
          ))}
          {entry.moreCount > 0 && (
            // The sentence says it too
            <span
              aria-hidden="true"
              className="flex aspect-2/3 min-w-0 basis-12 items-center justify-center rounded-lg bg-card text-sm font-semibold text-muted-foreground"
            >
              +{entry.moreCount}
            </span>
          )}
        </div>
      </div>
    </li>
  );
}

/**
 * The sentence of an entry: "remy watched Example Movie and Night Shift S01E02", or "You watched …"
 * for the User's own.
 */
export function FeedSentence({entry}: {entry: FeedEntryRow}) {
  const {t} = useTranslation('core');
  const emphasis = <span className="font-semibold text-foreground" />;
  return entry.isYours ? (
    <Trans
      t={t}
      i18nKey={$ => $.core.home.youWatched}
      values={{contents: entry.contentList}}
      components={{contents: emphasis}}
    />
  ) : (
    <Trans
      t={t}
      i18nKey={$ => $.core.home.userWatched}
      values={{name: entry.user.username, contents: entry.contentList}}
      components={{name: emphasis, contents: emphasis}}
    />
  );
}

/** The button that loads the next page, or tries again after it failed. */
function ShowMore({feed}: {feed: ActivityFeed}) {
  const {t} = useTranslation('core');
  return (
    <div className="flex flex-col items-start gap-related">
      {feed.loadMoreFailed && (
        <p role="alert" className="text-sm text-destructive">
          {t($ => $.core.errors.somethingWentWrong)}
        </p>
      )}
      <Button
        variant="secondary"
        size="sm"
        disabled={feed.isLoadingMore}
        aria-busy={feed.isLoadingMore}
        onClick={feed.loadMore}
      >
        {feed.loadMoreFailed ? t($ => $.core.controls.tryAgain) : t($ => $.core.home.showMore)}
      </Button>
    </div>
  );
}
