import {createFileRoute} from '@tanstack/react-router';
import {myRequestsQuery, useMyRequests} from '@watchclub/core/requests/requests';
import {useTranslation} from 'react-i18next';
import {Page} from '@/components/layouts/page';
import {NoRequests, OnTheWay, ReadyToWatch} from '@/components/requests/my-requests';

/**
 * My Requests, where Users follow the Content they requested: those ready to watch, then those on
 * the way. Opening it saves that the User saw the ones that became ready.
 */
export const Route = createFileRoute('/_shell/my-requests')({
  loader: ({context}) => context.queryClient.ensureQueryData(myRequestsQuery),
  component: MyRequests,
});

function MyRequests() {
  const {t} = useTranslation('core');
  // The loader loaded them, or showed the error
  const {status, ready, onTheWay} = useMyRequests();
  const hasNone = status === 'done' && ready.length === 0 && onTheWay.length === 0;
  return (
    <Page title={t($ => $.core.myRequests.title)}>
      {hasNone && <NoRequests />}
      {ready.length > 0 && <ReadyToWatch requests={ready} />}
      {onTheWay.length > 0 && <OnTheWay requests={onTheWay} />}
    </Page>
  );
}
