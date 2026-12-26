import type {ConversationSummary, Message, UserSummary} from '@watchclub/api';
import {describe, expect, it, vi} from 'vitest';
import {
  correspondentOf,
  isGroup,
  recipientsOf,
  usePosterRecommenders,
} from '../../src/conversations/words';
import {createI18n} from '../../src/l10n';

/** The app's translations, which a test sets to its language */
let i18n = createI18n('en-US');

vi.mock('react-i18next', () => ({useTranslation: () => i18n}));

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
const ADA: UserSummary = {id: 'ada', username: 'ada', profile_picture_id: null};
const LEA: UserSummary = {id: 'lea', username: 'lea', profile_picture_id: null};
const REMY: UserSummary = {id: 'remy', username: 'remy', profile_picture_id: null};
const VINZ: UserSummary = {id: 'vinz', username: 'vinz', profile_picture_id: null};
// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case

/** Returns a Conversation between the Participants, that the recommender started. */
function conversation(
  participants: UserSummary[],
  recommender: UserSummary | null,
): ConversationSummary {
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  const recommendation: Message = {id: 'm1', author: recommender, text: null, posted_at: ''};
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
      release_date: null,
      runtime_seconds: null,
      media_group_count: 0,
    },
    participants,
    recommendation,
    last_message: recommendation,
    unread_message_count: 0,
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  };
}

describe('recipientsOf', () => {
  it('leaves out who recommended it, and puts the User first', () => {
    expect(recipientsOf([ADA, LEA, REMY], ADA, REMY.id)).toEqual([REMY, LEA]);
  });

  it('keeps every Participant once who recommended it is deleted', () => {
    expect(recipientsOf([LEA, REMY], null, REMY.id)).toEqual([REMY, LEA]);
  });
});

describe('correspondentOf', () => {
  it('is who recommended it to the User', () => {
    expect(correspondentOf(conversation([ADA, LEA, REMY], LEA), REMY.id)).toEqual({
      user: LEA,
      othersCount: 1,
    });
  });

  it('is the first recipient when the User recommended it', () => {
    expect(correspondentOf(conversation([ADA, LEA, REMY], REMY), REMY.id)).toEqual({
      user: ADA,
      othersCount: 1,
    });
  });

  it('is nobody once everybody else is deleted', () => {
    expect(correspondentOf(conversation([REMY], REMY), REMY.id)).toEqual({
      user: null,
      othersCount: 0,
    });
  });
});

describe('isGroup', () => {
  it('is whether more than two Users talk', () => {
    expect(isGroup(conversation([ADA, REMY], ADA))).toBe(false);
    expect(isGroup(conversation([ADA, LEA, REMY], ADA))).toBe(true);
  });
});

describe('usePosterRecommenders', () => {
  it.each([
    {
      locale: 'en-US',
      one: 'Recommended by lea',
      two: 'Recommended by lea and vinz',
      four: 'Recommended by lea, vinz, ada, and remy',
    },
    {
      locale: 'fr-FR',
      one: 'Recommandation de lea',
      two: 'Recommandation de lea et vinz',
      four: 'Recommandation de lea, vinz, ada et remy',
    },
    {
      locale: 'pl-PL',
      one: 'Polecane przez lea',
      two: 'Polecane przez lea i vinz',
      four: 'Polecane przez lea, vinz, ada i remy',
    },
  ] as const)('names every recommender in $locale', ({locale, one, two, four}) => {
    i18n = createI18n(locale);

    expect(usePosterRecommenders([LEA])?.label).toBe(one);
    expect(usePosterRecommenders([LEA, VINZ])?.label).toBe(two);
    expect(usePosterRecommenders([LEA, VINZ, ADA, REMY])?.label).toBe(four);
  });

  it('is null without recommenders', () => {
    expect(usePosterRecommenders([])).toBeNull();
  });

  it('shows the first three recommenders', () => {
    expect(usePosterRecommenders([LEA, VINZ])?.users).toEqual([LEA, VINZ]);
    expect(usePosterRecommenders([LEA, VINZ, ADA, REMY])?.users).toEqual([LEA, VINZ, ADA]);
  });
});
