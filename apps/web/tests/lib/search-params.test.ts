import {describe, expect, it} from 'vitest';
import {parseSearch, stringifySearch} from '@/lib/search-params';

describe('stringifySearch', () => {
  it('writes each value as text, and a list as one parameter per value', () => {
    expect(
      stringifySearch({
        genres: ['drama', 'comedy'],
        decades: [1990],
        minRating: 7,
        query: 'adélie marchand',
      }),
    ).toBe('?genres=drama&genres=comedy&decades=1990&minRating=7&query=ad%C3%A9lie+marchand');
  });

  it('leaves out undefined, null and empty lists', () => {
    expect(stringifySearch({genres: [], minRating: null, query: undefined})).toBe('');
  });
});

describe('parseSearch', () => {
  it('reads a parameter given once as text, even a number, and one given several times as a list', () => {
    expect(parseSearch('?genres=drama&genres=comedy&decades=1990&query=1907')).toEqual({
      genres: ['drama', 'comedy'],
      decades: '1990',
      query: '1907',
    });
  });

  it('reads what stringifySearch writes', () => {
    const search = {genres: ['drama', 'comedy', 'war'], query: 'adélie'};
    expect(parseSearch(stringifySearch(search))).toEqual(search);
  });
});
