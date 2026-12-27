import type {PlaybackMedia, PlaybackPart} from '@watchclub/api';
import {describe, expect, it} from 'vitest';
import {mediaSubtitle} from '../../src/playback/titles';

/** Returns an Episode with its season and its number. */
function episode(season: number, number: number): PlaybackMedia {
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  return {id: `${season}-${number}`, title: null, group_number: season, number_in_group: number};
}

/** Says "Part 2" as the Player's English does. */
function numberedPart(number: number): string {
  return `Part ${number}`;
}

describe('mediaSubtitle', () => {
  it.each([
    ['one Episode', [episode(1, 3)], 'S01E03'],
    ['two Episodes', [episode(1, 3), episode(1, 4)], 'S01E03–E04'],
    ['three Episodes', [episode(1, 3), episode(1, 4), episode(1, 5)], 'S01E03–E05'],
    ['the end of a season and a special', [episode(1, 9), episode(0, 1)], 'S01E09–S00E01'],
  ])('names %s', (_what, media, subtitle) => {
    expect(mediaSubtitle(media, [], numberedPart)).toBe(subtitle);
  });

  it('names the Parts after the Episode, and alone for another Content', () => {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    const movie: PlaybackMedia = {
      id: 'movie',
      title: null,
      group_number: null,
      number_in_group: null,
    };
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
    const parts: PlaybackPart[] = [
      {number: 1, name: 'Prelims'},
      {number: 2, name: null},
    ];

    expect(mediaSubtitle([episode(6, 15)], parts, numberedPart)).toBe('S06E15 · Prelims, Part 2');
    expect(mediaSubtitle([movie], parts, numberedPart)).toBe('Prelims, Part 2');
    expect(mediaSubtitle([movie], [], numberedPart)).toBeNull();
  });
});
