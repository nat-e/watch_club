/**
 * The words Conversations show, in both apps: who recommended a Content to whom, the last Message
 * of a Conversation in the Inbox, and the details of its Content.
 */
import type * as api from '@watchclub/api';
import {useTranslation} from 'react-i18next';
import {useUserName} from '../accounts/users';
import {useContentTypeNames, useFormatRuntime} from '../contents/content';
import {useFormatList} from '../l10n';

/**
 * Returns the details a Conversation shows about its Content: its year, its type, and a Movie's
 * runtime or a TV Show's number of seasons, such as "2003", "Movie" and "1 hr 44 min".
 */
export function useRecommendedContentDetails(): (content: api.RecommendedContent) => string[] {
  const {t} = useTranslation('core');
  const contentTypeNames = useContentTypeNames();
  const formatRuntime = useFormatRuntime();
  return content => {
    const details: string[] = [];
    if (content.release_date !== null) {
      details.push(content.release_date.slice(0, 4));
    }
    details.push(contentTypeNames[content.content_type]);
    if (content.content_type === 'tv_show' && content.media_group_count > 0) {
      details.push(t($ => $.core.contents.seasonCount, {count: content.media_group_count}));
    } else if (content.runtime_seconds !== null) {
      details.push(formatRuntime(content.runtime_seconds));
    }
    return details;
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

/**
 * Returns the names of the Users the Content was recommended to, "you" for the User: "you and
 * vinz".
 */
export function useRecipientNames(): (
  recipients: readonly api.UserSummary[],
  currentUserId: string,
) => string {
  const {t} = useTranslation('core');
  const formatList = useFormatList();
  return (recipients, currentUserId) =>
    formatList(
      recipients.map(recipient =>
        recipient.id === currentUserId ? t($ => $.core.conversations.you) : recipient.username,
      ),
    );
}

/** Who recommended a Content to whom, as the sentences about a recommendation name them. */
export interface RecommendationWords {
  /** Whether the User recommended it, which sentences such as "You recommended it" say */
  isYours: boolean;
  /** Who recommended it: their Username, or "Deleted user" */
  recommender: string;
  /** Whom to, as a list, "you" for the User: "you and lea" */
  recipients: string;
  /** Whom to, the User first, then by Username, for their avatars */
  recipientUsers: api.UserSummary[];
}

/**
 * Returns who recommended a Content to whom in a Conversation, which each app puts into its
 * sentences, such as "[avatar] remy recommended it to [avatars] you and lea".
 */
export function useRecommendationWords(): (
  participants: readonly api.UserSummary[],
  recommender: api.UserSummary | null,
  currentUserId: string,
) => RecommendationWords {
  const userName = useUserName();
  const recipientNames = useRecipientNames();
  return (participants, recommender, currentUserId) => {
    const recipientUsers = recipientsOf(participants, recommender, currentUserId);
    return {
      isYours: recommender?.id === currentUserId,
      recommender: userName(recommender),
      recipients: recipientNames(recipientUsers, currentUserId),
      recipientUsers,
    };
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
 * Returns what Recommend says it does, once the User picked whom to: "Starts a conversation with
 * lea.", or "Starts one group conversation with lea and vinz."
 */
export function useRecommendSummary(): (recipients: readonly api.UserSummary[]) => string {
  const {t} = useTranslation('core');
  const formatList = useFormatList();
  return recipients => {
    const names = recipients.map(recipient => recipient.username);
    return names.length === 1
      ? t($ => $.core.recommend.startsConversation, {name: formatList(names)})
      : t($ => $.core.recommend.startsGroupConversation, {names: formatList(names)});
  };
}

/** The most recommenders a poster shows, which leaves room for the watch badge on a phone */
const MAX_POSTER_RECOMMENDERS = 3;

/** The Users who recommended a Content to the User, as its poster shows them. */
export interface PosterRecommenders {
  /** The first ones, for their avatars */
  users: readonly api.UserSummary[];
  /** "Recommended by lea and vinz", which names every one */
  label: string;
}

/** Returns the recommenders that a Content's poster shows, or null when it has none. */
export function usePosterRecommenders(
  recommenders: readonly api.UserSummary[],
): PosterRecommenders | null {
  const {t} = useTranslation('core');
  const formatList = useFormatList();
  if (recommenders.length === 0) {
    return null;
  }
  const names = formatList(recommenders.map(recommender => recommender.username));
  return {
    users: recommenders.slice(0, MAX_POSTER_RECOMMENDERS),
    label: t($ => $.core.conversations.recommendedBy, {name: names}),
  };
}

/**
 * Returns who recommended a Content, as a Conversation's bar says it: "Recommended by remy", by
 * you, or by a deleted User.
 */
export function useRecommendedBy(): (
  recommender: api.UserSummary | null,
  currentUserId: string,
) => string {
  const {t} = useTranslation('core');
  return (recommender, currentUserId) => {
    if (recommender === null) {
      return t($ => $.core.conversations.recommendedByDeletedUser);
    }
    return recommender.id === currentUserId
      ? t($ => $.core.conversations.recommendedByYou)
      : t($ => $.core.conversations.recommendedBy, {name: recommender.username});
  };
}
