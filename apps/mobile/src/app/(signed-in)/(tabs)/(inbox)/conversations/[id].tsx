import {useLocalSearchParams} from 'expo-router';
import {ConversationScreen} from '@/components/conversations/conversation-screen';

/** A Conversation, which opens over the Inbox, under its Content's title. */
export default function Conversation() {
  const {id} = useLocalSearchParams<{id: string}>();
  return <ConversationScreen key={id} conversationId={id} />;
}
