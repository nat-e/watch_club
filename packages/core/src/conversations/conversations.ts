/**
 * Conversations: Users recommend Content to each other and talk about it in their Inbox, as both
 * apps show them: the Inbox, an open Conversation, Recommend, and the Conversations on a Content's
 * page.
 *
 * There are no live updates: screens fetch again when they open and when the app comes back to the
 * foreground, and each change reloads what it changes.
 */
import {formOptions} from '@tanstack/react-form';
import {
  mutationOptions,
  type QueryClient,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from '@tanstack/react-query';
import * as api from '@watchclub/api';
import {useEffect, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {useCurrentUser} from '../accounts/current-user';
import {useContentTypeNames, useFormatRuntime} from '../contents/content';
import {layOutThread, type Thread} from './thread';

/** The most characters a Message's text has, without the spaces around it */
export const MESSAGE_MAX_LENGTH = 2_000;

/** The query of the User's Inbox: their Conversations, the one with the latest Message first. */
export const inboxQuery = queryOptions(api.listConversationsOptions());

/**
 * The query of the number of the User's Conversations with unread Messages, which the Inbox's link
 * shows. It reloads when the app comes back to the foreground, and after the User reads or posts.
 */
export const unreadCountQuery = queryOptions(api.countUnreadConversationsOptions());

/** The query of the Users the User can recommend Content to: every other User, by Username. */
export const recipientsQuery = queryOptions(api.listRecipientsOptions());

/** Returns the query of a Conversation, with all its Messages and the User's read marker. */
export function conversationQuery(conversationId: string) {
  return queryOptions(
    // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
    api.getConversationOptions({path: {conversation_id: conversationId}}),
  );
}

/** The Inbox, as its screen shows it. */
export interface InboxScreen {
  /** The progress of loading it: it loads when the screen opens */
  status: 'loading' | 'failed' | 'done';
  /** The one with the latest Message first */
  conversations: api.ConversationSummary[];
  /** Loads it again, after it failed */
  retry: () => void;
}

/** Returns the User's Inbox. */
export function useInbox(): InboxScreen {
  const inbox = useQuery(inboxQuery);
  return {
    status: inbox.data ? 'done' : inbox.isError ? 'failed' : 'loading',
    conversations: inbox.data ?? [],
    retry: () => {
      void inbox.refetch();
    },
  };
}

/** An open Conversation, as its screen shows it. */
export interface ConversationScreen {
  /** The progress of loading it: `not_found` when there's no such Conversation, for the User */
  status: 'loading' | 'failed' | 'not_found' | 'done';
  conversation?: api.Conversation;
  /** Its Messages as the screen lays them out, once it's loaded */
  thread?: Thread;
  /** Loads it again, after it failed */
  retry: () => void;
}

/**
 * Returns an open Conversation, and marks it read up to its last Message after each load: when it
 * opens, and when the app comes back to the foreground. The unread line stays where the User's
 * read marker was when it opened.
 */
export function useConversation(conversationId: string): ConversationScreen {
  const user = useCurrentUser();
  const queryClient = useQueryClient();
  const query = useQuery(conversationQuery(conversationId));
  const conversation = query.data;

  // The read marker when the screen opened, kept while it's open, even once marked read
  const [opened, setOpened] = useState<{conversationId: string; readUpTo: string | null}>();
  if (conversation && opened?.conversationId !== conversationId) {
    setOpened({conversationId, readUpTo: conversation.read_up_to});
  }

  const lastMessageId = conversation?.messages.at(-1)?.id;
  const readUpTo = conversation?.read_up_to;
  useEffect(() => {
    if (lastMessageId !== undefined && lastMessageId !== readUpTo) {
      void markRead(queryClient, conversationId, lastMessageId);
    }
  }, [queryClient, conversationId, lastMessageId, readUpTo]);

  let status: ConversationScreen['status'] = 'loading';
  if (conversation) {
    status = 'done';
  } else if (api.hasCode(query.error, 'not_found')) {
    status = 'not_found';
  } else if (query.isError) {
    status = 'failed';
  }
  const readUpToWhenOpened =
    opened?.conversationId === conversationId ? opened.readUpTo : (readUpTo ?? null);
  return {
    status,
    conversation,
    thread: conversation && layOutThread(conversation, readUpToWhenOpened, user.id),
    retry: () => {
      void query.refetch();
    },
  };
}

/**
 * Saves that the User read the Conversation up to the Message, then reloads the Inbox and the
 * number of unread Conversations. When it fails, the next load tries again.
 */
async function markRead(
  queryClient: QueryClient,
  conversationId: string,
  messageId: string,
): Promise<void> {
  const {error} = await api.markRead({
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    path: {conversation_id: conversationId},
    body: {message_id: messageId},
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  });
  if (error) {
    return;
  }
  queryClient.setQueryData(conversationQuery(conversationId).queryKey, cached =>
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    cached === undefined ? cached : {...cached, read_up_to: messageId},
  );
  await Promise.all([
    queryClient.invalidateQueries({queryKey: inboxQuery.queryKey}),
    queryClient.invalidateQueries({queryKey: unreadCountQuery.queryKey}),
  ]);
}

/**
 * Returns the options of the form that posts a Message in the Conversation, for each app's
 * `useAppForm`. It does nothing while the text is blank, and empties once the Message is posted,
 * which reloads the Conversation and the Inbox.
 */
export function useMessageFormOptions(conversationId: string) {
  const {t} = useTranslation('core');
  const post = useMutation(messageMutation);
  return formOptions({
    defaultValues: {text: ''},
    onSubmit: async ({value, formApi, createValidationError}) => {
      if (value.text.trim() === '') {
        return null;
      }
      try {
        await post.mutateAsync({conversationId, text: value.text});
      } catch {
        return createValidationError(t($ => $.core.conversations.sendFailed));
      }
      formApi.reset();
      return null;
    },
  });
}

/** The mutation that posts a Message, then reloads its Conversation and the Inbox. */
const messageMutation = mutationOptions({
  mutationFn: async ({conversationId, text}: {conversationId: string; text: string}) => {
    await api.postMessage({
      // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
      path: {conversation_id: conversationId},
      body: {text},
      throwOnError: true,
    });
  },
  onSuccess: async (_result, {conversationId}, _onMutateResult, {client}) => {
    await Promise.all([
      client.invalidateQueries({queryKey: conversationQuery(conversationId).queryKey}),
      client.invalidateQueries({queryKey: inboxQuery.queryKey}),
    ]);
  },
});

/** The User's Conversations about a Content, as its page shows them. */
export interface ConversationsAbout {
  /** The one with the latest Message first */
  conversations: api.ConversationSummary[];
  /** The IDs of the Users who recommended the Content to the User, which Recommend marks */
  recommenderIds: ReadonlySet<string>;
}

/** Returns the User's Conversations about the Content, from their Inbox. */
export function useConversationsAbout(contentId: string): ConversationsAbout {
  const user = useCurrentUser();
  const {data: inbox = []} = useQuery(inboxQuery);
  const conversations = inbox.filter(conversation => conversation.content.id === contentId);
  const recommenderIds = new Set<string>();
  for (const conversation of conversations) {
    const recommender = conversation.recommendation.author;
    if (recommender && recommender.id !== user.id) {
      recommenderIds.add(recommender.id);
    }
  }
  return {conversations, recommenderIds};
}

/** The values of the Recommend form. */
interface RecommendFormValues {
  /** The Users to recommend the Content to */
  recipientIds: string[];
  /** Why they'll love it, optional */
  text: string;
}

/**
 * Returns the options of the form that recommends the Content, for each app's `useAppForm`: whom
 * to, and why they'll love it. Once it's recommended, which reloads the Inbox, `onRecommended`
 * gets the words that say to whom.
 */
export function useRecommendFormOptions(
  contentId: string,
  onRecommended: (confirmation: string) => void,
) {
  const {t} = useTranslation('core');
  const nameList = useNameList();
  const {data: recipients = []} = useQuery(recipientsQuery);
  const recommend = useMutation(recommendationMutation);
  const defaultValues: RecommendFormValues = {recipientIds: [], text: ''};
  const chooseRecipient = t($ => $.core.recommend.chooseRecipient);
  const textTooLong = t($ => $.core.recommend.textTooLong, {max: MESSAGE_MAX_LENGTH});

  return formOptions({
    defaultValues,
    validators: [
      {
        // On submit only: nobody is chosen at first
        triggers: [],
        run: ({value, createErrorMap}) => {
          const errors = createErrorMap();
          if (value.recipientIds.length === 0) {
            errors.fields.recipientIds = chooseRecipient;
          }
          if (value.text.trim().length > MESSAGE_MAX_LENGTH) {
            errors.fields.text = textTooLong;
          }
          return errors;
        },
      },
    ],
    onSubmit: async ({value, createValidationError}) => {
      try {
        await recommend.mutateAsync({
          // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
          content_id: contentId,
          recipient_ids: value.recipientIds,
          // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
          text: value.text,
        });
      } catch (error) {
        if (api.hasCode(error, 'no_recipients')) {
          return createValidationError({fields: {recipientIds: chooseRecipient}});
        }
        if (api.hasCode(error, 'text_too_long')) {
          return createValidationError({fields: {text: textTooLong}});
        }
        return createValidationError(t($ => $.core.errors.somethingWentWrong));
      }
      const names = recipients
        .filter(recipient => value.recipientIds.includes(recipient.id))
        .map(recipient => recipient.username);
      onRecommended(t($ => $.core.recommend.recommended, {names: nameList(names)}));
      return null;
    },
  });
}

/**
 * Returns the words of the Recommend card on a Content's page, which name its type in French:
 * "Recommend it to friends, tell them why they'll love it, and talk about it together."
 */
export function useRecommendHint(contentType: api.ContentType): string {
  const {t} = useTranslation('core');
  switch (contentType) {
    case 'movie':
      return t($ => $.core.recommend.hint, {context: 'movie'});
    case 'tv_show':
      return t($ => $.core.recommend.hint, {context: 'tvShow'});
    case 'sports_event':
      return t($ => $.core.recommend.hint, {context: 'sportsEvent'});
    case 'book':
      return t($ => $.core.recommend.hint, {context: 'book'});
  }
}

/**
 * Returns "Recommended it to you", which Recommend shows beside a User who recommended the Content
 * to the User, and which names its type in French.
 */
export function useRecommendedItToYou(contentType: api.ContentType): string {
  const {t} = useTranslation('core');
  switch (contentType) {
    case 'movie':
      return t($ => $.core.recommend.recommendedItToYou, {context: 'movie'});
    case 'tv_show':
      return t($ => $.core.recommend.recommendedItToYou, {context: 'tvShow'});
    case 'sports_event':
      return t($ => $.core.recommend.recommendedItToYou, {context: 'sportsEvent'});
    case 'book':
      return t($ => $.core.recommend.recommendedItToYou, {context: 'book'});
  }
}

/**
 * Returns who recommended the Content in a Conversation, as its card on the Content's page says it:
 * "lea recommended it", or "You recommended it".
 */
export function useRecommenderWords(): (
  recommender: api.UserSummary | null,
  currentUserId: string,
) => string {
  const {t} = useTranslation('core');
  const userName = useUserName();
  return (recommender, currentUserId) =>
    recommender?.id === currentUserId
      ? t($ => $.core.recommend.youRecommendedIt)
      : t($ => $.core.recommend.recommenderRecommendedIt, {recommender: userName(recommender)});
}

/**
 * Returns what Recommend says it does, once the User picked whom to: "Starts a conversation with
 * lea.", or "Starts one group conversation with lea and vinz."
 */
export function useRecommendSummary(): (recipients: readonly api.UserSummary[]) => string {
  const {t} = useTranslation('core');
  const nameList = useNameList();
  return recipients => {
    const names = recipients.map(recipient => recipient.username);
    return names.length === 1
      ? t($ => $.core.recommend.startsConversation, {name: nameList(names)})
      : t($ => $.core.recommend.startsGroupConversation, {names: nameList(names)});
  };
}

/** The mutation that recommends a Content, which starts a Conversation, then reloads the Inbox. */
const recommendationMutation = mutationOptions({
  mutationFn: async (recommendation: api.Recommendation) => {
    await api.recommendContent({body: recommendation, throwOnError: true});
  },
  onSuccess: async (_result, _recommendation, _onMutateResult, {client}) => {
    await client.invalidateQueries({queryKey: inboxQuery.queryKey});
  },
});

/**
 * Returns the facts a Conversation shows about its Content: its year, its type, and a Movie's
 * runtime or a TV Show's number of seasons, such as "2001", "Movie" and "2 hr 2 min".
 */
export function useRecommendedContentFacts(): (content: api.RecommendedContent) => string[] {
  const {t} = useTranslation('core');
  const contentTypeNames = useContentTypeNames();
  const formatRuntime = useFormatRuntime();
  return content => {
    const facts: string[] = [];
    if (content.release_date !== null) {
      facts.push(content.release_date.slice(0, 4));
    }
    facts.push(contentTypeNames[content.content_type]);
    if (content.content_type === 'tv_show' && content.media_group_count > 0) {
      facts.push(t($ => $.core.contents.seasonCount, {count: content.media_group_count}));
    } else if (content.runtime_seconds !== null) {
      facts.push(formatRuntime(content.runtime_seconds));
    }
    return facts;
  };
}

/** Returns whether a Conversation has more than two Participants, which names its Messages' authors. */
export function isGroup(conversation: {participants: api.UserSummary[]}): boolean {
  return conversation.participants.length > 2;
}

/**
 * Returns the Users the Content was recommended to: the Participants besides who recommended it,
 * the User first, then by Username. A deleted User is no longer one.
 */
export function recipientsOf(
  participants: readonly api.UserSummary[],
  recommender: api.UserSummary | null,
  currentUserId: string,
): api.UserSummary[] {
  const recipients = participants.filter(participant => participant.id !== recommender?.id);
  return [
    ...recipients.filter(recipient => recipient.id === currentUserId),
    ...recipients.filter(recipient => recipient.id !== currentUserId),
  ];
}

/** Whom the User talks with in a Conversation, as its row in the Inbox shows them. */
export interface Correspondent {
  /** Who recommended it, or else the first other Participant, or null when they're all deleted */
  user: api.UserSummary | null;
  /** The number of the other Participants besides them */
  othersCount: number;
}

/** Returns whom the User talks with in the Conversation. */
export function correspondentOf(
  conversation: api.ConversationSummary,
  currentUserId: string,
): Correspondent {
  const others = conversation.participants.filter(participant => participant.id !== currentUserId);
  const recommender = conversation.recommendation.author;
  const user = recommender && recommender.id !== currentUserId ? recommender : (others[0] ?? null);
  return {user, othersCount: others.filter(other => other.id !== user?.id).length};
}

/** Returns the name of a User, or "Deleted user" once they're deleted. */
export function useUserName(): (user: api.UserSummary | null) => string {
  const {t} = useTranslation('core');
  return user => user?.username ?? t($ => $.core.conversations.deletedUser);
}

/** Returns names as a list in the app's language: "lea and vinz", or "bastou, lea and vinz". */
export function useNameList(): (names: readonly string[]) => string {
  const {t} = useTranslation('core');
  return names => {
    const last = names.at(-1) ?? '';
    if (names.length < 2) {
      return last;
    }
    const first = names.slice(0, -1).join(', ');
    return names.length === 2
      ? t($ => $.core.conversations.nameListOfTwo, {first, last})
      : t($ => $.core.conversations.nameListOfMore, {first, last});
  };
}

/**
 * Returns the names of the Users the Content was recommended to, "you" for the User: "you and
 * vinz".
 */
export function useRecipientNames(): (
  recipients: readonly api.UserSummary[],
  currentUserId: string,
) => string {
  const {t} = useTranslation('core');
  const nameList = useNameList();
  return (recipients, currentUserId) =>
    nameList(
      recipients.map(recipient =>
        recipient.id === currentUserId ? t($ => $.core.conversations.you) : recipient.username,
      ),
    );
}

/**
 * Returns who recommended the Content to whom: "lea recommended it to you and vinz", or "You
 * recommended it to lea".
 */
export function useRecommendedIt(): (
  participants: readonly api.UserSummary[],
  recommender: api.UserSummary | null,
  currentUserId: string,
) => string {
  const {t} = useTranslation('core');
  const userName = useUserName();
  const recipientNames = useRecipientNames();
  return (participants, recommender, currentUserId) => {
    const recipients = recipientNames(
      recipientsOf(participants, recommender, currentUserId),
      currentUserId,
    );
    return recommender?.id === currentUserId
      ? t($ => $.core.conversations.youRecommendedItTo, {recipients})
      : t($ => $.core.conversations.recommendedItTo, {
          recommender: userName(recommender),
          recipients,
        });
  };
}

/**
 * Returns the words of a Conversation's last Message in the Inbox: "You: …" for the User's own,
 * the author's name in a group, and "Recommended it" for a recommendation without text.
 */
export function useLastMessagePreview(): (
  conversation: api.ConversationSummary,
  currentUserId: string,
) => string {
  const {t} = useTranslation('core');
  const userName = useUserName();
  return (conversation, currentUserId) => {
    const {author, text: messageText} = conversation.last_message;
    const text = messageText ?? t($ => $.core.conversations.recommendedIt);
    if (author?.id === currentUserId) {
      return t($ => $.core.conversations.previewOfYours, {text});
    }
    if (isGroup(conversation)) {
      return t($ => $.core.conversations.previewOfAuthor, {name: userName(author), text});
    }
    return text;
  };
}
