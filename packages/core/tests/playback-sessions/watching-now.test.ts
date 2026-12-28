import type {Locale, MediaNumbers, UserWatchingNow} from '@watchclub/api';
import {describe, expect, it} from 'vitest';
import {createI18n} from '../../src/l10n';
import {watchingNowRow} from '../../src/playback-sessions/watching-now';

/** Returns remy, who watches these Media of a Content. */
function watching(media: MediaNumbers[]): UserWatchingNow {
  return {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    user: {id: 'remy', username: 'remy', profile_picture_id: null},
    content: {
      id: 'content',
      content_type: 'tv_show',
      external_id: '9000001',
      title: 'Night Shift',
      poster: null,
    },
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
    media,
  };
}

/** Returns an Episode of season 1. */
function episode(number: number): MediaNumbers {
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  return {group_number: 1, number_in_group: number};
}

/** Returns what the row of remy, who watches these Media, says to this User, in this Locale. */
function detailsFor(media: MediaNumbers[], userId = 'ada', locale: Locale = 'en-US'): string {
  const t = createI18n(locale).getFixedT(locale, 'core');
  return watchingNowRow(watching(media), userId, t).details;
}

describe('watchingNowRow', () => {
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  const movie: MediaNumbers = {group_number: null, number_in_group: null};

  it('names the User alone for a Movie', () => {
    expect(detailsFor([movie])).toBe('remy');
  });

  it('adds the Episode, or both of a file of two', () => {
    expect(detailsFor([episode(2)])).toBe('remy · S01E02');
    expect(detailsFor([episode(2), episode(3)])).toBe('remy · S01E02–E03');
  });

  it("tells the current User that it's them", () => {
    expect(detailsFor([movie], 'remy')).toBe('You');
    expect(detailsFor([episode(2)], 'remy', 'en-US')).toBe('You · S01E02');
    expect(detailsFor([episode(2)], 'remy', 'fr-FR')).toBe('Toi · S01E02');
    expect(detailsFor([episode(2)], 'remy', 'pl-PL')).toBe('Ty · S01E02');
  });
});
