import {createFileRoute} from '@tanstack/react-router';
import {forYouQuery} from '@watchclub/core/home/for-you';
import {
  continueWatchingQuery,
  useContinueWatching,
} from '@watchclub/core/watch-progress/watch-progress';
import {useTranslation} from 'react-i18next';
import {ForYouSection} from '@/components/home/for-you';
import {Page} from '@/components/layouts/page';
import {SomethingWentWrong} from '@/components/something-went-wrong';
import {Button} from '@/components/ui/button';
import {ContinueWatchingSections} from '@/components/watch-progress/continue-watching';

/**
 * Home, where signed-in Users land: what's up next for them, then what was addressed to them. Each
 * fails on its own.
 */
export const Route = createFileRoute('/_shell/')({
  loader: ({context}) => {
    // Home opens without waiting for For You, which shows below the rest once it loads
    void context.queryClient.prefetchQuery(forYouQuery);
    return context.queryClient.prefetchQuery(continueWatchingQuery);
  },
  component: Home,
});

function Home() {
  const {t} = useTranslation('core');
  const continueWatching = useContinueWatching();
  return (
    <Page title={t($ => $.core.home.title)} width="full">
      {continueWatching.status === 'failed' && (
        <div className="flex flex-col items-start gap-2">
          <SomethingWentWrong />
          <Button variant="secondary" onClick={continueWatching.retry}>
            {t($ => $.core.controls.tryAgain)}
          </Button>
        </div>
      )}
      {continueWatching.status === 'done' && (
        <ContinueWatchingSections continueWatching={continueWatching} />
      )}
      <ForYouSection />
    </Page>
  );
}
