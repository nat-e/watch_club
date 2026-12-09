import type {Content, ConversationSummary} from '@watchclub/api';
import {useCurrentUser} from '@watchclub/core/accounts/current-user';
import {useConversationsAbout} from '@watchclub/core/conversations/conversations';
import {formatClockOrDay} from '@watchclub/core/conversations/thread';
import {
  recipientsOf,
  useRecipientNames,
  useRecommendHint,
  useUserName,
} from '@watchclub/core/conversations/words';
import {router} from 'expo-router';
import {SymbolView} from 'expo-symbols';
import {Trans, useTranslation} from 'react-i18next';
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
  const highlight = String(useCSSVariable('--color-highlight'));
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
          className="w-72 flex-row items-center gap-4 rounded-xl border border-highlight-border bg-highlight-subtle p-4 shadow-sm active:bg-pressed focus:border-ring"
        >
          <View className="size-12 items-center justify-center rounded-full border border-highlight-border">
            <SymbolView
              name={{ios: 'paperplane', android: 'send'}}
              tintColor={highlight}
              size={20}
            />
          </View>
          <View className="flex-1 gap-1">
            <Text className="text-base font-semibold text-highlight">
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
 * A Conversation read as a sentence, as in the Phoenix app: who recommended it and when, its text
 * as a quote, then whom to. It opens the Conversation in the Inbox.
 */
function ConversationCard({conversation}: {conversation: ConversationSummary}) {
  const {t, i18n} = useTranslation('core');
  const user = useCurrentUser();
  const userName = useUserName();
  const recipientNames = useRecipientNames();
  const {recommendation} = conversation;
  const recommender = recommendation.author;
  const recipients = recipientsOf(conversation.participants, recommender, user.id);

  return (
    <Pressable
      accessibilityRole="button"
      onPress={() => {
        openConversationScreen(conversation.id);
      }}
      className="w-72 gap-4 rounded-xl border border-border-subtle bg-card p-4 shadow-sm active:bg-pressed focus:border-ring"
    >
      <View className="gap-2">
        <View className="flex-row items-center gap-2">
          <UserAvatar user={recommender} />
          <Text numberOfLines={1} className="flex-1 text-sm text-muted-foreground">
            {recommender?.id === user.id ? (
              t($ => $.core.recommend.youRecommendedIt)
            ) : (
              <Trans
                t={t}
                i18nKey={$ => $.core.recommend.recommenderRecommendedIt}
                values={{recommender: userName(recommender)}}
                components={{recommender: <Text className="font-semibold text-foreground" />}}
              />
            )}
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
          <Trans
            t={t}
            i18nKey={$ => $.core.recommend.toRecipients}
            values={{recipients: recipientNames(recipients, user.id)}}
            components={{recipients: <Text />}}
          />
        </Text>
      </View>
    </Pressable>
  );
}
