import type {Credit} from '@watchclub/api';
import {describe, expect, it} from 'vitest';
import {
  creditedPeople,
  formatRating,
  initials,
  longDate,
  tmdbUrl,
} from '../../src/contents/content';

describe('formatRating', () => {
  it('writes the rating to one decimal, as the language does', () => {
    expect(formatRating(8, 'en-US')).toBe('8.0');
    expect(formatRating(7.9, 'fr-FR')).toBe('7,9');
  });
});

describe('longDate', () => {
  it('writes the day in full, as the language does', () => {
    expect(longDate('2024-11-09', 'en-US')).toBe('November 9, 2024');
    expect(longDate('2024-11-09', 'fr-FR')).toBe('9 novembre 2024');
  });
});

describe('initials', () => {
  it('takes the first letter of the first two words', () => {
    expect(initials('Marie-Claire Delorme')).toBe('MD');
    expect(initials(' Bastien ')).toBe('B');
    expect(initials('Nora Bell Whitlock')).toBe('NB');
  });
});

describe('creditedPeople', () => {
  it("leaves out a Sports Event's league, which its details show", () => {
    const league: Credit = {kind: 'league', name: 'ICF', character: null, photo: null};
    const author: Credit = {kind: 'author', name: 'E.M.W. Hollis', character: null, photo: null};

    expect(creditedPeople([league, author])).toEqual([author]);
  });
});

describe('tmdbUrl', () => {
  it('links to the Movie or TV Show on TMDB', () => {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    expect(tmdbUrl({content_type: 'movie', external_id: '9000001'})).toBe(
      'https://www.themoviedb.org/movie/9000001',
    );
    expect(tmdbUrl({content_type: 'tv_show', external_id: '9000002'})).toBe(
      'https://www.themoviedb.org/tv/9000002',
    );
    expect(tmdbUrl({content_type: 'book', external_id: '9100001'})).toBeNull();
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  });
});
