import type {MediaNumbers, UserWatchingNow} from '@watchclub/api';
import {describe, expect, it} from 'vitest';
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

describe('watchingNowRow', () => {
  it('names the User alone for a Movie', () => {
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    const movie: MediaNumbers = {group_number: null, number_in_group: null};
    expect(watchingNowRow(watching([movie])).details).toBe('remy');
  });

  it('adds the Episode, or both of a file of two', () => {
    expect(watchingNowRow(watching([episode(2)])).details).toBe('remy · S01E02');
    expect(watchingNowRow(watching([episode(2), episode(3)])).details).toBe('remy · S01E02–E03');
  });
});
