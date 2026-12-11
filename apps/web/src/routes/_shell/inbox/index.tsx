import {createFileRoute} from '@tanstack/react-router';
import {useInbox} from '@watchclub/core/conversations/conversations';
import {OpenFirstItem} from '@/components/layouts/split-view';

/**
 * The Inbox while the User hasn't picked a Conversation. As in the Phoenix app, the latest opens
 * where the list shows beside it, which marks it read; elsewhere the list shows alone.
 */
export const Route = createFileRoute('/_shell/inbox/')({component: OpenLatestConversation});

function OpenLatestConversation() {
  const {conversations} = useInbox();
  return <OpenFirstItem itemRoute="/inbox/$id" firstItemId={conversations[0]?.id} />;
}
