import {createFileRoute} from '@tanstack/react-router';
import {useInbox} from '@watchclub/core/conversations/conversations';
import {ConversationView} from '@/components/conversations/conversation';
import {useMediaQuery} from '@/hooks/use-media-query';

/**
 * The Inbox while the User hasn't picked a Conversation: the latest shows beside the list on wide
 * screens, and nothing does on the others, where the list shows alone.
 */
export const Route = createFileRoute('/_shell/inbox/')({component: LatestConversation});

/** The width from which the Inbox shows the list beside a Conversation: Tailwind's `xl` */
const BESIDE_LIST_QUERY = '(min-width: 80rem)';

function LatestConversation() {
  const {conversations} = useInbox();
  // Not only hidden on narrow screens: opening it marks it read
  const isBesideList = useMediaQuery(BESIDE_LIST_QUERY);
  const latest = conversations[0];
  if (!isBesideList || latest === undefined) {
    return null;
  }
  return <ConversationView key={latest.id} conversationId={latest.id} />;
}
