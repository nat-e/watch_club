import {useInbox} from '@watchclub/core/conversations/conversations';
import {router} from 'expo-router';
import {useTranslation} from 'react-i18next';
import {ActivityIndicator, FlatList, View} from 'react-native';
import {ConversationRow} from '@/components/conversations/conversation-row';
import {StatusScreen} from '@/components/layouts/status-screen';
import {TabToolbar} from '@/components/layouts/tab-toolbar';

/**
 * The Inbox, where Users see their Conversations, the one with the latest Message first. Each opens
 * over it.
 */
export default function Inbox() {
  return (
    <>
      <TabToolbar />
      <InboxContent />
    </>
  );
}

/** The User's Conversations, or what shows in their place, such as a spinner or an error. */
function InboxContent() {
  const {t} = useTranslation('core');
  const {status, conversations, retry} = useInbox();

  switch (status) {
    case 'loading':
      return (
        <View className="flex-1 items-center justify-center">
          <ActivityIndicator accessibilityLabel={t($ => $.core.contents.loading)} />
        </View>
      );
    case 'failed':
      return (
        <StatusScreen
          description={t($ => $.core.errors.somethingWentWrong)}
          actions={[{label: t($ => $.core.controls.tryAgain), onPress: retry}]}
        />
      );
    case 'done':
      break;
  }
  if (conversations.length === 0) {
    return (
      <StatusScreen
        title={t($ => $.core.inbox.emptyTitle)}
        description={t($ => $.core.inbox.emptyDescription)}
        actions={[
          {
            label: t($ => $.core.browse.title),
            onPress: () => {
              router.navigate('/browse');
            },
          },
        ]}
      />
    );
  }
  return (
    <FlatList
      data={conversations}
      keyExtractor={conversation => conversation.id}
      renderItem={({item}) => <ConversationRow conversation={item} />}
      contentInsetAdjustmentBehavior="automatic"
      contentContainerClassName="py-2"
    />
  );
}
