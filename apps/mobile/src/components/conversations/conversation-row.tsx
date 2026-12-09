import type {ConversationSummary} from '@watchclub/api';
import {useCurrentUser} from '@watchclub/core/accounts/current-user';
import {formatClockOrDay} from '@watchclub/core/conversations/thread';
import {correspondentOf, isGroup, useLastMessagePreview} from '@watchclub/core/conversations/words';
import {router} from 'expo-router';
import {useTranslation} from 'react-i18next';
import {Pressable, Text, View} from 'react-native';
import {Poster} from '@/components/contents/poster';
import {UserAvatar} from '@/components/conversations/user-avatar';

/** Opens the Conversation's screen, in the Inbox tab, which holds the Conversations. */
export function openConversationScreen(conversationId: string): void {
  router.push({pathname: '/conversations/[id]', params: {id: conversationId}});
}

/**
 * A Conversation in the Inbox: the Content's poster with the avatar of whom the User talks with,
 * the Content's title and when the last Message came, then that Message and how many the User
 * hasn't read.
 */
export function ConversationRow({conversation}: {conversation: ConversationSummary}) {
  const {t, i18n} = useTranslation('core');
  const user = useCurrentUser();
  const lastMessagePreview = useLastMessagePreview();
  const correspondent = correspondentOf(conversation, user.id);
  const unreadCount = conversation.unread_message_count;

  return (
    <Pressable
      accessibilityRole="button"
      onPress={() => {
        openConversationScreen(conversation.id);
      }}
      className="flex-row items-center gap-4 px-4 py-2 active:bg-pressed focus:bg-accent"
    >
      <View>
        <Poster image={conversation.content.poster} width={48} />
        {/* Over the poster's corner, so it doesn't push the text */}
        <View className="absolute -right-1 -bottom-2 flex-row items-center">
          <UserAvatar user={correspondent.user} />
          {isGroup(conversation) && correspondent.othersCount > 0 && (
            <Text
              accessibilityLabel={t($ => $.core.conversations.andOthers, {
                count: correspondent.othersCount,
              })}
              className="-ml-1 overflow-hidden rounded-full border border-border bg-secondary px-1 text-xs font-semibold text-foreground"
            >
              {`+${correspondent.othersCount}`}
            </Text>
          )}
        </View>
      </View>
      <View className="flex-1 gap-1">
        <View className="flex-row items-baseline gap-2">
          <Text numberOfLines={1} className="flex-1 text-base font-semibold text-foreground">
            {conversation.content.title}
          </Text>
          <Text
            className={`text-xs ${unreadCount > 0 ? 'font-semibold text-highlight' : 'text-subtle-foreground'}`}
          >
            {formatClockOrDay(conversation.last_message.posted_at, i18n.language)}
          </Text>
        </View>
        <View className="flex-row items-center gap-2">
          <Text numberOfLines={1} className="flex-1 text-sm text-muted-foreground">
            {lastMessagePreview(conversation, user.id)}
          </Text>
          {unreadCount > 0 && (
            <Text
              accessibilityLabel={t($ => $.core.conversations.unreadMessages, {count: unreadCount})}
              className="overflow-hidden rounded-full border border-highlight-border bg-highlight-subtle px-2 py-0.5 text-xs font-semibold text-highlight"
            >
              {unreadCount}
            </Text>
          )}
        </View>
      </View>
    </Pressable>
  );
}
