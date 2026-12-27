import {Stack} from 'expo-router';
import {useTranslation} from 'react-i18next';
import {TabStack} from '@/components/layouts/tab-stack';

// A link to a Conversation, such as from a Content's screen, opens the Inbox below it, for the back
// button
// biome-ignore lint/style/useNamingConvention: Expo Router reads this name
export const unstable_settings = {anchor: 'inbox'};

/** The Inbox, and the Conversations that open over it, under a header with their name. */
export default function InboxLayout() {
  const {t} = useTranslation('core');

  return (
    <TabStack>
      <Stack.Screen name="inbox" options={{title: t($ => $.core.inbox.title)}} />
      <Stack.Screen name="conversations/[id]" options={{title: ''}} />
    </TabStack>
  );
}
