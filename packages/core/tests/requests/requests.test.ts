import {describe, expect, it} from 'vitest';
import {downloadedPercent, needsFrequentRefresh} from '../../src/requests/requests';

describe('needsFrequentRefresh', () => {
  it('is true while a Source looks for the Content at first, downloads it, or WatchClub imports it', () => {
    expect(needsFrequentRefresh({kind: 'searching'})).toBe(true);
    expect(needsFrequentRefresh({kind: 'downloading', percent: 52})).toBe(true);
    expect(needsFrequentRefresh({kind: 'importing'})).toBe(true);
  });

  it('is false for the statuses that change rarely, or never again', () => {
    expect(needsFrequentRefresh({kind: 'not_found'})).toBe(false);
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    expect(needsFrequentRefresh({kind: 'not_released', release_date: '2027-01-01'})).toBe(false);
    expect(needsFrequentRefresh({kind: 'failed'})).toBe(false);
    expect(needsFrequentRefresh({kind: 'completed'})).toBe(false);
  });
});

describe('downloadedPercent', () => {
  it('is how much is done while downloading, and null otherwise', () => {
    expect(downloadedPercent({kind: 'downloading', percent: 52})).toBe(52);
    expect(downloadedPercent({kind: 'importing'})).toBeNull();
  });
});
