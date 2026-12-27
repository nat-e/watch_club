import type {Conversation, Message, UserSummary} from '@watchclub/api';
import {describe, expect, it} from 'vitest';
import {formatClockOrDay, layOutThread} from '../../src/conversations/thread';

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
const ADA: UserSummary = {
  id: '01a1f51d-0000-7000-8000-00000000000a',
  username: 'ada',
  profile_picture_id: null,
};
const REMY: UserSummary = {
  id: '01a1f51d-0000-7000-8000-00000000000b',
  username: 'remy',
  profile_picture_id: null,
};
// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case

/** Returns a Message by the author, posted at the moment, such as `2026-12-08T10:00:00Z`. */
function message(
  id: string,
  author: UserSummary | null,
  postedAt: string,
  text: string | null = 'Hi',
): Message {
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  return {id, author, text, posted_at: postedAt};
}

/** Returns a Conversation between Ada and Remy with these Messages. */
function conversation(messages: Message[]): Conversation {
  return {
    id: 'conversation',
    content: {
      id: 'content',
      // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
      content_type: 'movie',
      external_id: '9000001',
      title: 'Adélie',
      poster: null,
      backdrop: null,
      release_date: '2003-10-08',
      runtime_seconds: 6_240,
      media_group_count: 0,
      // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
    },
    participants: [ADA, REMY],
    messages,
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    read_up_to: null,
  };
}

describe('layOutThread', () => {
  const recommendation = message('m1', ADA, '2026-12-07T10:00:00Z', 'Watch it');

  it('shows the recommendation as new to its recipient until they read it', () => {
    const thread = layOutThread(conversation([recommendation]), null, REMY.id);

    expect(thread.recommendation).toBe(recommendation);
    expect(thread.isRecommendationNew).toBe(true);
    expect(thread.replies).toEqual([]);
    expect(layOutThread(conversation([recommendation]), 'm1', REMY.id).isRecommendationNew).toBe(
      false,
    );
  });

  it('never shows the User their own Messages as unread', () => {
    const thread = layOutThread(
      conversation([recommendation, message('m2', ADA, '2026-12-07T10:05:00Z')]),
      null,
      ADA.id,
    );

    expect(thread.isRecommendationNew).toBe(false);
    expect(thread.unreadReplyCount).toBe(0);
    expect(thread.replies.map(reply => reply.startsUnread)).toEqual([false]);
  });

  it('puts the unread line above the first reply after the marker by somebody else', () => {
    const thread = layOutThread(
      conversation([
        recommendation,
        message('m2', REMY, '2026-12-07T10:05:00Z'),
        message('m3', ADA, '2026-12-07T10:06:00Z'),
        message('m4', ADA, '2026-12-07T10:07:00Z'),
      ]),
      'm2',
      REMY.id,
    );

    expect(thread.replies.map(reply => reply.startsUnread)).toEqual([false, true, false]);
    expect(thread.unreadReplyCount).toBe(2);
  });

  it("counts a deleted User's Messages as somebody else's", () => {
    const thread = layOutThread(
      conversation([recommendation, message('m2', null, '2026-12-07T10:05:00Z')]),
      'm1',
      REMY.id,
    );

    expect(thread.unreadReplyCount).toBe(1);
  });

  it('starts a run with each author, each day and the unread line', () => {
    const thread = layOutThread(
      conversation([
        recommendation,
        message('m2', REMY, '2026-12-07T10:05:00Z'),
        message('m3', REMY, '2026-12-07T10:06:00Z'),
        message('m4', ADA, '2026-12-07T10:07:00Z'),
        message('m5', ADA, '2026-12-07T10:08:00Z'),
        message('m6', ADA, '2026-12-08T10:08:00Z'),
      ]),
      'm4',
      REMY.id,
    );

    expect(thread.replies.map(reply => reply.startsRun)).toEqual([true, false, true, true, true]);
    expect(thread.replies.map(reply => reply.startsDay)).toEqual([true, false, false, false, true]);
    expect(thread.replies.map(reply => reply.isMine)).toEqual([true, true, false, false, false]);
  });
});

describe('formatClockOrDay', () => {
  const now = new Date(2026, 11, 9, 18, 0);

  it('writes the time today, the weekday this week, and the date before', () => {
    expect(formatClockOrDay(new Date(2026, 11, 9, 9, 30).toISOString(), 'en-US', now)).toBe(
      '9:30 AM',
    );
    expect(formatClockOrDay(new Date(2026, 11, 7, 9, 30).toISOString(), 'en-US', now)).toBe('Mon');
    expect(formatClockOrDay(new Date(2026, 10, 2, 9, 30).toISOString(), 'en-US', now)).toBe(
      'Nov 2',
    );
  });
});
