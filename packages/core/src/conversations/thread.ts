/**
 * The thread of an open Conversation, as both apps draw it: the recommendation, then the replies by
 * day and by runs of one author, with a line above the first one the User hadn't read. Also the
 * moments the Inbox and a Conversation show, in the device's time zone.
 */
import type {Conversation, Message} from '@watchclub/api';
import {useTranslation} from 'react-i18next';

/** The number of days that show as a weekday in the Inbox, rather than as a date */
const DAYS_SHOWN_AS_WEEKDAY = 7;

/** An open Conversation's Messages, as its screen shows them. */
export interface Thread {
  /** The first Message, which the Conversation's header shows */
  recommendation: Message;
  /** Whether the User hadn't read the recommendation when the screen opened: it shows New */
  isRecommendationNew: boolean;
  /** The Messages after the recommendation, in posting order */
  replies: ThreadReply[];
  /** The number of replies the User hadn't read when the screen opened, which the unread line says */
  unreadReplyCount: number;
}

/** A reply in the thread, with how it joins the ones before it. */
export interface ThreadReply {
  message: Message;
  /** Whether it's the User's own, which shows on the other side */
  isMine: boolean;
  /** Whether it's the first of its day, which shows the day's label above it */
  startsDay: boolean;
  /** Whether it's the first the User hadn't read, which shows the unread line above it */
  startsUnread: boolean;
  /** Whether it starts a run of replies by one author, which shows their avatar and name once */
  startsRun: boolean;
}

/**
 * Returns the Conversation's thread, for the User. `readUpToWhenOpened` is their read marker when
 * the screen opened, so the unread line stays put once the screen marks the Conversation read. The
 * unread Messages are those after it by somebody else.
 */
export function layOutThread(
  conversation: Conversation,
  readUpToWhenOpened: string | null,
  currentUserId: string,
): Thread {
  const [recommendation, ...replies] = conversation.messages;
  if (recommendation === undefined) {
    throw new Error('a Conversation starts with its recommendation');
  }
  // -1, before the recommendation, while the User has read nothing
  const markerIndex = conversation.messages.findIndex(message => message.id === readUpToWhenOpened);
  const isUnread = (message: Message, index: number) =>
    index > markerIndex && message.author?.id !== currentUserId;

  const firstUnreadReplyIndex = replies.findIndex((reply, index) => isUnread(reply, index + 1));
  const threadReplies = replies.map((message, index): ThreadReply => {
    const previous = replies[index - 1];
    const startsDay = previous === undefined || !isSameDay(previous.posted_at, message.posted_at);
    const startsUnread = index === firstUnreadReplyIndex;
    return {
      message,
      isMine: message.author?.id === currentUserId,
      startsDay,
      startsUnread,
      startsRun: startsDay || startsUnread || previous?.author?.id !== message.author?.id,
    };
  });

  return {
    recommendation,
    isRecommendationNew: isUnread(recommendation, 0),
    replies: threadReplies,
    unreadReplyCount: replies.filter((reply, index) => isUnread(reply, index + 1)).length,
  };
}

/** Returns the time of day of a moment, such as "3:48 PM". */
export function formatClock(moment: string, language: string): string {
  return new Date(moment).toLocaleTimeString(language, {hour: 'numeric', minute: '2-digit'});
}

/**
 * Returns when a Conversation's last Message came, as its row in the Inbox shows it: the time
 * today, the weekday this week, or the date before.
 */
export function formatClockOrDay(moment: string, language: string, now = new Date()): string {
  const date = new Date(moment);
  const daysAgo = daysBetween(date, now);
  if (daysAgo === 0) {
    return formatClock(moment, language);
  }
  if (daysAgo < DAYS_SHOWN_AS_WEEKDAY) {
    return date.toLocaleDateString(language, {weekday: 'short'});
  }
  return date.toLocaleDateString(language, {month: 'short', day: 'numeric'});
}

/** Returns the label of a day of replies: "Today", "Yesterday", or "Monday, June 2". */
export function useDayLabel(): (moment: string) => string {
  const {t, i18n} = useTranslation('core');
  return moment => {
    const date = new Date(moment);
    const daysAgo = daysBetween(date, new Date());
    if (daysAgo === 0) {
      return t($ => $.core.conversations.today);
    }
    if (daysAgo === 1) {
      return t($ => $.core.conversations.yesterday);
    }
    return date.toLocaleDateString(i18n.language, {
      weekday: 'long',
      month: 'long',
      day: 'numeric',
    });
  };
}

/** Returns whether both moments fall on the same day, in the device's time zone. */
function isSameDay(first: string, second: string): boolean {
  return new Date(first).toDateString() === new Date(second).toDateString();
}

/** Returns how many days `earlier` is before `later`, by the calendar of the device's time zone. */
function daysBetween(earlier: Date, later: Date): number {
  const startOfDay = (moment: Date) =>
    new Date(moment.getFullYear(), moment.getMonth(), moment.getDate()).getTime();
  return Math.round((startOfDay(later) - startOfDay(earlier)) / (24 * 60 * 60 * 1000));
}
