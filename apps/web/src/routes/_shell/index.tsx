import {createFileRoute} from '@tanstack/react-router';
import {continueWatchingQuery} from '@watchclub/core/watch-progress/watch-progress';
import {useTranslation} from 'react-i18next';
import {Page} from '@/components/layouts/page';
import {ContinueWatchingSections} from '@/components/watch-progress/continue-watching';

/** Home, where signed-in Users land: what's up next for them. */
export const Route = createFileRoute('/_shell/')({
  loader: ({context}) => context.queryClient.ensureQueryData(continueWatchingQuery),
  component: Home,
});

function Home() {
  const {t} = useTranslation('core');
  return (
    <Page title={t($ => $.core.home.title)} width="full">
      <ContinueWatchingSections />
    </Page>
  );
}
