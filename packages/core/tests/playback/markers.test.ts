import type {Marker} from '@watchclub/api';
import {describe, expect, it} from 'vitest';
import {skipMarkerAt} from '../../src/playback/markers';

function marker(kind: Marker['kind'], start: number, end: number): Marker {
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  return {kind, start_seconds: start, end_seconds: end};
}

describe('skipMarkerAt', () => {
  const intro = marker('intro', 44, 61);
  const credits = marker('credits', 220, 240);

  it.each([
    {position: 'before it', seconds: 43.9, expected: null},
    {position: 'at its start', seconds: 44, expected: intro},
    {position: 'just over a second before its end', seconds: 59.9, expected: intro},
    {position: 'a second before its end', seconds: 60, expected: null},
    {position: 'where a jump to its end can land', seconds: 60.95, expected: null},
    {position: 'at its end', seconds: 61, expected: null},
    {position: 'during the Credits', seconds: 230, expected: null},
  ])('returns the Intro only while it plays: $position', ({seconds, expected}) => {
    expect(skipMarkerAt([intro, credits], seconds)).toBe(expected);
  });

  it('returns a Recap, then the Intro that overlaps it', () => {
    const recap = marker('recap', 0, 50);

    expect(skipMarkerAt([recap, intro], 45)).toBe(recap);
    expect(skipMarkerAt([recap, intro], recap.end_seconds)).toBe(intro);
  });

  it('returns nothing without Markers', () => {
    expect(skipMarkerAt([], 10)).toBeNull();
  });
});
