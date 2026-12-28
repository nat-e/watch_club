import {createFileRoute} from '@tanstack/react-router';
import {activityFeedQuery, useActivityFeed} from '@watchclub/core/activity-feed/activity-feed';
import {forYouQuery} from '@watchclub/core/home/for-you';
import {newInLibraryQuery} from '@watchclub/core/library/new-in-library';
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
import {NewInLibrarySection} from '@/components/library/new-in-library';
import {WatchingNowSection} from '@/components/playback-sessions/watching-now';
import {ContinueWatchingSections} from '@/components/watch-progress/continue-watching';

/**
 * Home, where signed-in Users land: what's up next for them, then what was addressed to them,
 * what's new in the Library, and what everyone is up to. Each fails on its own.
 */
export const Route = createFileRoute('/_shell/')({
  loader: async ({context}) => {
    const {queryClient} = context;
    // Home opens without waiting for For You and what's new in the Library, which show below the rest
    // once they load
    void queryClient.prefetchQuery(forYouQuery);
    void queryClient.prefetchQuery(newInLibraryQuery);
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
  const watchingNow = useWatchingNow();
  const feed = useActivityFeed();
  const hasSecondColumn = watchingNow.length > 0 || feed.isVisible;

  return (
    <Page title={t($ => $.core.home.title)} width="full">
      <ContinueWatchingSections continueWatching={continueWatching}>
        {upNext => (
          <div
            className={cn(
              'grid grid-cols-1 gap-6',
              // As wide a gap as the page's margins, which the rows on the left scroll into
              hasSecondColumn && '@4xl:grid-cols-[minmax(0,1fr)_20rem] @4xl:gap-x-page',
            )}
          >
            <div className="flex min-w-0 flex-col gap-6">
              {upNext}
              <ForYouSection />
              <NewInLibrarySection />
            </div>
            {hasSecondColumn && (
              <div className="flex min-w-0 flex-col gap-6">
                <WatchingNowSection rows={watchingNow} />
                <ActivityFeedSection feed={feed} />
              </div>
            )}
          </div>
        )}
      </ContinueWatchingSections>
    </Page>
  );
}
