import {createFileRoute} from '@tanstack/react-router';
import {
  continueWatchingQuery,
  useContinueWatching,
} from '@watchclub/core/watch-progress/watch-progress';
import {useTranslation} from 'react-i18next';
import {Page} from '@/components/layouts/page';
import {SomethingWentWrong} from '@/components/something-went-wrong';
import {Button} from '@/components/ui/button';
import {ContinueWatchingSections} from '@/components/watch-progress/continue-watching';

/** Home, where signed-in Users land: what's up next for them. */
export const Route = createFileRoute('/_shell/')({
  loader: ({context}) => context.queryClient.prefetchQuery(continueWatchingQuery),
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
    </Page>
  );
}
