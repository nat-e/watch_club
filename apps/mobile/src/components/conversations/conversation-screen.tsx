import type {Conversation, UserSummary} from '@watchclub/api';
import {useCurrentUser} from '@watchclub/core/accounts/current-user';
import {
  MESSAGE_MAX_LENGTH,
  useConversation,
  useMessageFormOptions,
} from '@watchclub/core/conversations/conversations';
import {
  formatClock,
  formatClockOrDay,
  type Thread,
  type ThreadReply,
  useDayLabel,
} from '@watchclub/core/conversations/thread';
import {
  isGroup,
  recipientsOf,
  useRecipientNames,
  useRecommendedContentFacts,
  useUserName,
} from '@watchclub/core/conversations/words';
import {Stack} from 'expo-router';
import {useHeaderHeight} from 'expo-router/react-navigation';
import {SymbolView} from 'expo-symbols';
import {Fragment, useRef} from 'react';
import {Trans, useTranslation} from 'react-i18next';
import {
  ActivityIndicator,
  KeyboardAvoidingView,
  Platform,
  Pressable,
  ScrollView,
  type ScrollViewInstance,
  Text,
  TextInput,
  View,
} from 'react-native';
import {useSafeAreaInsets} from 'react-native-safe-area-context';
import {useCSSVariable} from 'uniwind';
import {openContentScreen} from '@/components/contents/content-screen';
import {SizedImage} from '@/components/contents/sized-image';
import {UserAvatar} from '@/components/conversations/user-avatar';
import {useAppForm} from '@/components/forms/form';
import {StatusScreen} from '@/components/layouts/status-screen';
import {PlayOrRequestButton} from '@/components/requests/play-or-request-button';
import {useHiddenTabBar} from '@/tab-bar';

/** The space above the unread line when the screen opens on it, in points */
const UNREAD_LINE_MARGIN = 16;

/**
 * An open Conversation, under its Content's title, over the whole screen: its header with the
 * Content and the recommendation, then the replies, and the field to post one above the keyboard.
 * It opens at the first unread reply, or at the latest, and marks the Conversation read.
 */
export function ConversationScreen({conversationId}: {conversationId: string}) {
  const {t} = useTranslation('core');
  const headerHeight = useHeaderHeight();
  const {status, conversation, thread, retry} = useConversation(conversationId);
  const scroll = useScrollToNewReplies(thread);
  useHiddenTabBar();

  if (status === 'not_found') {
    return <StatusScreen description={t($ => $.core.conversations.notFound)} actions={[]} />;
  }
  if (status === 'failed') {
    return (
      <StatusScreen
        description={t($ => $.core.errors.somethingWentWrong)}
        actions={[{label: t($ => $.core.controls.tryAgain), onPress: retry}]}
      />
    );
  }
  if (!conversation || !thread) {
    return (
      <View className="flex-1 items-center justify-center">
        <ActivityIndicator accessibilityLabel={t($ => $.core.contents.loading)} />
      </View>
    );
  }

  return (
    <>
      <Stack.Screen options={{title: conversation.content.title}} />
      {/* Android resizes the screen for the keyboard itself */}
      <KeyboardAvoidingView
        behavior={Platform.OS === 'ios' ? 'padding' : undefined}
        keyboardVerticalOffset={headerHeight}
        className="flex-1"
      >
        <ScrollView
          ref={scroll.ref}
          contentInsetAdjustmentBehavior="automatic"
          keyboardDismissMode="interactive"
          onScrollBeginDrag={scroll.onScrollBeginDrag}
          onLayout={scroll.onLayout}
          onContentSizeChange={scroll.onContentSizeChange}
        >
          <RecommendationHeader conversation={conversation} thread={thread} />
          <Replies
            conversation={conversation}
            thread={thread}
            onLayout={scroll.onRepliesLayout}
            onUnreadLineLayout={scroll.onUnreadLineLayout}
          />
        </ScrollView>
        <Composer conversationId={conversation.id} />
      </KeyboardAvoidingView>
    </>
  );
}

/**
 * Returns what scrolls the Conversation: to the line above the first unread reply, or else to the
 * end, as it opens, and again while its parts load and lay out, until the User scrolls. Then to the
 * end when a reply comes, such as the User's own.
 */
function useScrollToNewReplies(thread?: Thread) {
  const ref = useRef<ScrollViewInstance>(null);
  const repliesY = useRef(0);
  const unreadLineY = useRef<number | undefined>(undefined);
  // Until the User scrolls, the screen keeps its opening position as its parts lay out
  const isOpening = useRef(true);
  const shownReplyCount = useRef<number | undefined>(undefined);
  const replyCount = thread?.replies.length;

  const scrollToOpeningPosition = () => {
    if (unreadLineY.current === undefined) {
      ref.current?.scrollToEnd({animated: false});
    } else {
      ref.current?.scrollTo({
        y: repliesY.current + unreadLineY.current - UNREAD_LINE_MARGIN,
        animated: false,
      });
    }
  };

  return {
    ref,
    onScrollBeginDrag: () => {
      isOpening.current = false;
    },
    onRepliesLayout: (y: number) => {
      repliesY.current = y;
    },
    onUnreadLineLayout: (y: number) => {
      unreadLineY.current = y;
      if (isOpening.current) {
        scrollToOpeningPosition();
      }
    },
    onLayout: () => {
      if (isOpening.current && replyCount !== undefined) {
        scrollToOpeningPosition();
      }
    },
    onContentSizeChange: () => {
      if (replyCount === undefined) {
        return;
      }
      const previousCount = shownReplyCount.current;
      shownReplyCount.current = replyCount;
      if (previousCount !== undefined && replyCount > previousCount) {
        isOpening.current = false;
        ref.current?.scrollToEnd({animated: true});
      } else if (isOpening.current) {
        scrollToOpeningPosition();
      }
    },
  };
}

/**
 * On the Content's dimmed backdrop, centered, as in the Phoenix app: who recommended it to whom and
 * when, New until the User has read it, the Content's title, which opens its screen, its facts, the
 * recommendation's text as a big quote, then Play, or Request while it's missing from the Library.
 */
function RecommendationHeader({
  conversation,
  thread,
}: {
  conversation: Conversation;
  thread: Thread;
}) {
  const {t, i18n} = useTranslation('core');
  const contentFacts = useRecommendedContentFacts();
  const {content} = conversation;
  const {recommendation} = thread;

  return (
    <View className="items-center gap-4 px-4 pt-2 pb-4">
      {content.backdrop && (
        <View
          className="absolute inset-0"
          accessibilityElementsHidden
          importantForAccessibility="no-hide-descendants"
        >
          <SizedImage image={content.backdrop} style={{flex: 1}} />
          <View className="absolute inset-0 bg-background/80" />
        </View>
      )}
      <View className="flex-row flex-wrap items-center justify-center gap-2">
        <UserAvatar user={recommendation.author} size="sm" />
        <Text className="text-center text-sm text-muted-foreground">
          <RecommendedIt
            participants={conversation.participants}
            recommender={recommendation.author}
          />
        </Text>
        <Text className="text-xs text-subtle-foreground">
          {formatClockOrDay(recommendation.posted_at, i18n.language)}
        </Text>
        {thread.isRecommendationNew && (
          <Text className="overflow-hidden rounded-full border border-highlight-border bg-highlight-subtle px-2 py-0.5 text-xs font-semibold text-highlight">
            {t($ => $.core.conversations.new)}
          </Text>
        )}
      </View>
      <View className="items-center">
        <Pressable
          accessibilityRole="link"
          onPress={() => {
            openContentScreen(content);
          }}
          className="rounded-md focus:bg-accent"
        >
          <Text
            accessibilityRole="header"
            className="text-center font-heading text-2xl text-foreground"
          >
            {content.title}
          </Text>
        </Pressable>
        <Text className="text-center text-sm text-muted-foreground">
          {contentFacts(content).join(' · ')}
        </Text>
      </View>
      {recommendation.text !== null && (
        <Text className="text-center text-lg text-foreground">
          {t($ => $.core.conversations.quote, {text: recommendation.text})}
        </Text>
      )}
      <View className="w-full items-center">
        <PlayOrRequestButton content={content} />
      </View>
    </View>
  );
}

/**
 * "remy recommended it to you and lea", or "You recommended it to lea", with the recommender's name
 * in bold.
 */
function RecommendedIt({
  participants,
  recommender,
}: {
  participants: readonly UserSummary[];
  recommender: UserSummary | null;
}) {
  const {t} = useTranslation('core');
  const user = useCurrentUser();
  const userName = useUserName();
  const recipientNames = useRecipientNames();
  const values = {
    recommender: userName(recommender),
    recipients: recipientNames(recipientsOf(participants, recommender, user.id), user.id),
  };
  const components = {
    recommender: <Text className="font-semibold text-foreground" />,
    recipients: <Text />,
  };
  return recommender?.id === user.id ? (
    <Trans
      t={t}
      i18nKey={$ => $.core.conversations.youRecommendedItTo}
      values={values}
      components={components}
    />
  ) : (
    <Trans
      t={t}
      i18nKey={$ => $.core.conversations.recommendedItTo}
      values={values}
      components={components}
    />
  );
}

/**
 * The replies, by day, with a line above the first the User hadn't read. A run of replies by one
 * Participant shows their avatar and name once, in a group.
 */
function Replies({
  conversation,
  thread,
  onLayout,
  onUnreadLineLayout,
}: {
  conversation: Conversation;
  thread: Thread;
  /** Gets where the replies start in the Conversation */
  onLayout: (y: number) => void;
  /** Gets where the unread line is among the replies */
  onUnreadLineLayout: (y: number) => void;
}) {
  const {t} = useTranslation('core');
  const dayLabel = useDayLabel();
  const inGroup = isGroup(conversation);

  return (
    <View
      onLayout={event => {
        onLayout(event.nativeEvent.layout.y);
      }}
      className="px-4 pb-4"
    >
      {thread.replies.map(reply => (
        <Fragment key={reply.message.id}>
          {reply.startsDay && (
            <Text className="my-2 self-center overflow-hidden rounded-full border border-border bg-secondary px-2 py-0.5 text-xs font-semibold text-foreground">
              {dayLabel(reply.message.posted_at)}
            </Text>
          )}
          {reply.startsUnread && (
            <Text
              onLayout={event => {
                onUnreadLineLayout(event.nativeEvent.layout.y);
              }}
              className="-mx-4 my-2 bg-secondary py-1 text-center text-xs font-semibold text-muted-foreground"
            >
              {t($ => $.core.conversations.unreadMessages, {count: thread.unreadReplyCount})}
            </Text>
          )}
          <MessageBubble reply={reply} inGroup={inGroup} />
        </Fragment>
      ))}
    </View>
  );
}

/**
 * A reply, in a bubble with its time, on the right when it's the User's. A gap on the other side
 * keeps long ones apart. In a group, the first of a run by somebody else has their avatar and name.
 */
function MessageBubble({reply, inGroup}: {reply: ThreadReply; inGroup: boolean}) {
  const {i18n} = useTranslation();
  const userName = useUserName();
  const {message, isMine, startsRun} = reply;
  const showsAuthor = inGroup && !isMine;

  return (
    <View
      className={`flex-row items-start gap-2 ${isMine ? 'justify-end pl-12' : 'pr-12'} ${startsRun ? 'mt-4' : 'mt-1'}`}
    >
      {showsAuthor && (
        <View className="w-7">{startsRun && <UserAvatar user={message.author} />}</View>
      )}
      {/* Screen readers read the author, the text and the time together */}
      <View
        accessible
        className={`shrink rounded-lg px-2 py-1 ${isMine ? 'bg-selected' : 'bg-secondary'}`}
      >
        {showsAuthor && startsRun && (
          <Text className="text-xs font-semibold text-muted-foreground">
            {userName(message.author)}
          </Text>
        )}
        <Text className="text-base text-foreground">{message.text}</Text>
        <Text className="self-end text-xs text-subtle-foreground">
          {formatClock(message.posted_at, i18n.language)}
        </Text>
      </View>
    </View>
  );
}

/** The field to post a Message, at the bottom of the screen, with its send button. */
function Composer({conversationId}: {conversationId: string}) {
  const {t} = useTranslation('core');
  const insets = useSafeAreaInsets();
  const [primaryForeground, subtleForeground] = useCSSVariable([
    '--color-primary-foreground',
    '--color-subtle-foreground',
  ]).map(value => String(value));
  const form = useAppForm(useMessageFormOptions(conversationId));

  return (
    <View
      className="gap-1 border-t border-border bg-background px-4 pt-2"
      style={{paddingBottom: Math.max(insets.bottom, 8)}}
    >
      <View className="flex-row items-end gap-2">
        <form.Field name="text">
          {field => (
            <TextInput
              accessibilityLabel={t($ => $.core.conversations.message)}
              placeholder={t($ => $.core.conversations.messagePlaceholder)}
              placeholderTextColor={subtleForeground}
              multiline
              maxLength={MESSAGE_MAX_LENGTH}
              value={field.value}
              onChangeText={text => {
                field.handleChange(text);
              }}
              className="max-h-32 min-h-10 flex-1 rounded-xl border border-input px-3 py-2 text-base text-foreground"
            />
          )}
        </form.Field>
        <form.Subscribe selector={state => state.isSubmitting || state.values.text.trim() === ''}>
          {isDisabled => (
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={t($ => $.core.conversations.send)}
              disabled={isDisabled}
              onPress={() => {
                void form.handleSubmit();
              }}
              className={`size-10 items-center justify-center rounded-full bg-primary ${isDisabled ? 'opacity-50' : ''}`}
            >
              <SymbolView
                name={{ios: 'paperplane.fill', android: 'send'}}
                tintColor={primaryForeground}
                size={18}
              />
            </Pressable>
          )}
        </form.Subscribe>
      </View>
      <form.Subscribe selector={state => state.errors}>
        {errors =>
          errors[0] !== undefined && (
            <Text accessibilityRole="alert" className="text-sm text-destructive">
              {errors[0].message}
            </Text>
          )
        }
      </form.Subscribe>
    </View>
  );
}
