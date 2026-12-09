import {createFileRoute, useNavigate} from '@tanstack/react-router';
import {useInbox} from '@watchclub/core/conversations/conversations';
import {useEffect, useRef} from 'react';

/**
 * The Inbox while the User hasn't picked a Conversation. As in the Phoenix app, the latest opens
 * where the list shows beside it, which marks it read; elsewhere the list shows alone.
 */
export const Route = createFileRoute('/_shell/inbox/')({component: OpenLatestConversation});

function OpenLatestConversation() {
  const {conversations} = useInbox();
  const navigate = useNavigate();
  // In the Conversation's place, which only shows beside the list
  const place = useRef<HTMLDivElement>(null);
  const latestId = conversations[0]?.id;

  useEffect(() => {
    const isBesideList = place.current !== null && place.current.offsetParent !== null;
    if (latestId !== undefined && isBesideList) {
      void navigate({to: '/inbox/$id', params: {id: latestId}, replace: true});
    }
  }, [latestId, navigate]);

  return <div ref={place} />;
}
