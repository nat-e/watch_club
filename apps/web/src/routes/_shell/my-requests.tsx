import {createFileRoute} from '@tanstack/react-router';
import {markRequestsSeen, myRequestsQuery, useMyRequests} from '@watchclub/core/requests/requests';
import {useTranslation} from 'react-i18next';
import {Page} from '@/components/layouts/page';
import {MyRequestsContent} from '@/components/requests/my-requests';

/**
 * My Requests, where Users follow the Content they requested: those ready to watch, then those on
 * the way. Leaving it saves that the User saw the Unseen ones.
 */
export const Route = createFileRoute('/_shell/my-requests')({
  loader: ({context}) => context.queryClient.ensureQueryData(myRequestsQuery),
  onLeave: ({context}) => {
    void markRequestsSeen(context.queryClient);
  },
  component: MyRequests,
});

function MyRequests() {
  const {t} = useTranslation('core');
  const myRequests = useMyRequests();
  return (
    <Page title={t($ => $.core.myRequests.title)}>
      <MyRequestsContent myRequests={myRequests} />
    </Page>
  );
}
