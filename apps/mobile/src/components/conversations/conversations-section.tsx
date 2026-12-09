import type {Content, ConversationSummary} from '@watchclub/api';
import {useCurrentUser} from '@watchclub/core/accounts/current-user';
import {useConversationsAbout} from '@watchclub/core/conversations/conversations';
import {formatClockOrDay} from '@watchclub/core/conversations/thread';
import {
  recipientsOf,
  useRecipientNames,
  useRecommenderWords,
  useRecommendHint,
} from '@watchclub/core/conversations/words';
import {router} from 'expo-router';
import {SymbolView} from 'expo-symbols';
import {useTranslation} from 'react-i18next';
import {Pressable, Text, View} from 'react-native';
import {useCSSVariable} from 'uniwind';
import {openConversationScreen} from '@/components/conversations/conversation-row';
import {UserAvatar} from '@/components/conversations/user-avatar';
import {ScrollRow} from '@/components/scroll-row';

/**
 * The User's Conversations about the Content, on its screen, as cards in a row that scrolls
 * sideways, then the card that opens Recommend, which starts another.
 */
export function ConversationsSection({content}: {content: Content}) {
  const {t} = useTranslation('core');
  const primary = String(useCSSVariable('--color-primary'));
  const {conversations} = useConversationsAbout(content.id);
  const recommendHint = useRecommendHint(content.content_type);

  return (
    <View className="gap-3 pt-4">
      <Text accessibilityRole="header" className="px-4 font-heading text-xl text-foreground">
        {t($ => $.core.conversations.title)}
      </Text>
      <ScrollRow contentContainerClassName="gap-4 px-4">
        {conversations.map(conversation => (
          <ConversationCard key={conversation.id} conversation={conversation} />
        ))}
        <Pressable
          accessibilityRole="button"
          onPress={() => {
            router.push({
              pathname: '/recommend/[contentId]',
              params: {
                contentId: content.id,
                title: content.title,
                contentType: content.content_type,
              },
            });
          }}
          className="w-72 flex-row items-center gap-4 rounded-xl border border-primary-border bg-primary-subtle p-4 active:bg-pressed focus:border-ring"
        >
          <View className="size-10 items-center justify-center rounded-full border border-primary-border">
            <SymbolView name={{ios: 'paperplane', android: 'send'}} tintColor={primary} size={18} />
          </View>
          <View className="flex-1 gap-1">
            <Text className="text-base font-semibold text-primary">
              {t($ => $.core.recommend.recommend)}
            </Text>
            <Text className="text-sm text-muted-foreground">{recommendHint}</Text>
          </View>
        </Pressable>
      </ScrollRow>
    </View>
  );
}

/**
 * A Conversation read as a sentence: who recommended it and when, its text as a quote, then whom
 * to. It opens the Conversation in the Inbox.
 */
function ConversationCard({conversation}: {conversation: ConversationSummary}) {
  const {t, i18n} = useTranslation('core');
  const user = useCurrentUser();
  const recommenderWords = useRecommenderWords();
  const recipientNames = useRecipientNames();
  const {recommendation} = conversation;
  const recipients = recipientsOf(conversation.participants, recommendation.author, user.id);

  return (
    <Pressable
      accessibilityRole="button"
      onPress={() => {
        openConversationScreen(conversation.id);
      }}
      className="w-72 gap-4 rounded-xl border border-border bg-card p-4 active:bg-pressed focus:border-ring"
    >
      <View className="gap-2">
        <View className="flex-row items-center gap-2">
          <UserAvatar user={recommendation.author} size="sm" />
          <Text numberOfLines={1} className="flex-1 text-sm text-muted-foreground">
            {recommenderWords(recommendation.author, user.id)}
          </Text>
          <Text className="text-xs text-subtle-foreground">
            {formatClockOrDay(recommendation.posted_at, i18n.language)}
          </Text>
        </View>
        {recommendation.text !== null && (
          <Text numberOfLines={3} className="text-lg text-foreground">
            {t($ => $.core.conversations.quote, {text: recommendation.text})}
          </Text>
        )}
      </View>
      <View className="mt-auto flex-row items-center gap-2">
        <View className="flex-row">
          {recipients.map(recipient => (
            <UserAvatar key={recipient.id} user={recipient} size="sm" />
          ))}
        </View>
        <Text numberOfLines={2} className="flex-1 text-xs text-muted-foreground">
          {t($ => $.core.recommend.toRecipients, {
            recipients: recipientNames(recipients, user.id),
          })}
        </Text>
      </View>
    </Pressable>
  );
}
