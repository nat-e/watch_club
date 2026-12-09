import {createFileRoute} from '@tanstack/react-router';
import {conversationQuery} from '@watchclub/core/conversations/conversations';
import {ConversationView} from '@/components/conversations/conversation';

/**
 * A Conversation the User picked in the Inbox, or opened from a Content's page. Its data loads
 * before it opens, as when the pointer rests on its link, which doesn't mark it read.
 */
export const Route = createFileRoute('/_shell/inbox/$id')({
  loader: ({context, params}) => context.queryClient.prefetchQuery(conversationQuery(params.id)),
  component: OpenConversation,
});

function OpenConversation() {
  const {id} = Route.useParams();
  return <ConversationView key={id} conversationId={id} />;
}
