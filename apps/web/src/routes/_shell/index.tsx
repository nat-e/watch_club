import {createFileRoute} from '@tanstack/react-router';
import {activityFeedQuery, useActivityFeed} from '@watchclub/core/activity-feed/activity-feed';
import {forYouQuery} from '@watchclub/core/home/for-you';
import {useWatchingNow, watchingNowQuery} from '@watchclub/core/playback-sessions/watching-now';
import {
  continueWatchingQuery,
  useContinueWatching,
} from '@watchclub/core/watch-progress/watch-progress';
import {cn} from 'cn';
import {useTranslation} from 'react-i18next';
import {ActivityFeedSection} from '@/components/activity-feed/activity-feed';
import {ForYouSection} from '@/components/home/for-you';
import {Page} from '@/components/layouts/page';
import {WatchingNowSection} from '@/components/playback-sessions/watching-now';
import {SectionFailed} from '@/components/something-went-wrong';
import {Spotlight, UpNext, useHideItem} from '@/components/watch-progress/continue-watching';

/**
 * Home, where signed-in Users land: what's up next for them, then what was addressed to them, and
 * what the others are up to. Each fails on its own.
 */
export const Route = createFileRoute('/_shell/')({
  loader: async ({context}) => {
    const {queryClient} = context;
    // Home opens without waiting for For You, which shows below the rest once it loads
    void queryClient.prefetchQuery(forYouQuery);
    // The last two decide whether Home has a second column, which would otherwise shrink the first
    // one after it shows
    await Promise.all([
      queryClient.prefetchQuery(continueWatchingQuery),
      queryClient.prefetchQuery(watchingNowQuery),
      queryClient.prefetchInfiniteQuery(activityFeedQuery),
    ]);
  },
  component: Home,
});

function Home() {
  const {t} = useTranslation('core');
  const continueWatching = useContinueWatching();
  const {focusTarget, hideItem} = useHideItem(continueWatching);
  const [latest, ...upNext] = continueWatching.items;

  const watchingNow = useWatchingNow();
  const feed = useActivityFeed();
  const showsFeed = feed.status === 'failed' || feed.entries.length > 0;
  const hasOthers = watchingNow.length > 0 || showsFeed;

  return (
    <Page title={t($ => $.core.home.title)} width="full">
      <div
        ref={focusTarget}
        tabIndex={-1}
        className="@container flex min-w-0 flex-col gap-6 outline-none"
      >
        {continueWatching.status === 'failed' && <SectionFailed retry={continueWatching.retry} />}
        {latest && <Spotlight item={latest} onHide={hideItem} />}
        <div
          className={cn(
            'grid grid-cols-1 gap-6',
            // As wide a gap as the page's margins, which the rows on the left scroll into
            hasOthers && '@4xl:grid-cols-[minmax(0,1fr)_20rem] @4xl:gap-x-page',
          )}
        >
          <div className="flex min-w-0 flex-col gap-6">
            {upNext.length > 0 && <UpNext items={upNext} onHide={hideItem} />}
            <ForYouSection />
          </div>
          {hasOthers && (
            <div className="flex min-w-0 flex-col gap-6">
              {watchingNow.length > 0 && <WatchingNowSection rows={watchingNow} />}
              {showsFeed && <ActivityFeedSection feed={feed} />}
            </div>
          )}
        </div>
      </div>
    </Page>
  );
}
