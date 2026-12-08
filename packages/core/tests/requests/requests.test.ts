import {describe, expect, it} from 'vitest';
import {downloadedPercent, isInProgress} from '../../src/requests/requests';

describe('isInProgress', () => {
  it('is true while a Source looks for the Content, downloads it, or WatchClub imports it', () => {
    expect(isInProgress({kind: 'searching'})).toBe(true);
    expect(isInProgress({kind: 'downloading', percent: 52})).toBe(true);
    expect(isInProgress({kind: 'importing'})).toBe(true);
  });

  it('is false once nothing changes on its own', () => {
    expect(isInProgress({kind: 'not_found'})).toBe(false);
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    expect(isInProgress({kind: 'not_released', release_date: '2027-01-01'})).toBe(false);
    expect(isInProgress({kind: 'failed'})).toBe(false);
    expect(isInProgress({kind: 'completed'})).toBe(false);
  });
});

describe('downloadedPercent', () => {
  it('is how much is done while downloading, and null otherwise', () => {
    expect(downloadedPercent({kind: 'downloading', percent: 52})).toBe(52);
    expect(downloadedPercent({kind: 'importing'})).toBeNull();
  });
});
