import type {Thumbnails} from '@watchclub/api';
import {describe, expect, it} from 'vitest';
import {listThumbnails, thumbnailAt} from '../../src/playback/thumbnails';

/** Two sheets of 10 × 10 Thumbnails of 320 × 180 pixels, one every 5 seconds: 1000 seconds */
const ANSWER: Thumbnails = {
  // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
  sheet_urls: ['/sheet/0?token=t', '/sheet/1?token=t'],
  interval_seconds: 5,
  // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  columns: 10,
  rows: 10,
  width: 320,
  height: 180,
};

describe('thumbnailAt', () => {
  const thumbnails = listThumbnails(ANSWER);

  it.each([
    {position: 'at the start', seconds: 0, url: '/sheet/0?token=t', x: 0, y: 0},
    {position: 'just before the next', seconds: 4.9, url: '/sheet/0?token=t', x: 0, y: 0},
    {position: 'in the second row', seconds: 62, url: '/sheet/0?token=t', x: 640, y: 180},
    {position: "at a sheet's end", seconds: 499.9, url: '/sheet/0?token=t', x: 2880, y: 1620},
    {position: 'at the next sheet', seconds: 500, url: '/sheet/1?token=t', x: 0, y: 0},
    {position: 'past the end', seconds: 5000, url: '/sheet/1?token=t', x: 2880, y: 1620},
  ])('returns the rectangle $position', ({seconds, url, x, y}) => {
    expect(thumbnailAt(thumbnails, seconds)).toMatchObject({
      url,
      coords: {x, y},
      width: 320,
      height: 180,
      sheetWidth: 3200,
      sheetHeight: 1800,
    });
  });

  it('returns nothing until the server made them', () => {
    expect(thumbnailAt(listThumbnails(null), 10)).toBeUndefined();
  });
});
