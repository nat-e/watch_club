import {describe, expect, it} from 'vitest';
import {firstCharacter} from '@/lib/first-character';

describe('firstCharacter', () => {
  it.each([
    ['a letter', 'WatchClub', 'W'],
    ['a letter with a separate accent', 'E\u0301cran', 'E\u0301'],
    ['a flag', '🇫🇷 Club', '🇫🇷'],
    ['an emoji made of several', '👩‍👧 Club', '👩‍👧'],
    ['nothing', '', ''],
  ])('takes %s whole', (_, text, expected) => {
    expect(firstCharacter(text)).toBe(expected);
  });
});
