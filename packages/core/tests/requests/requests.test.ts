import {describe, expect, it} from 'vitest';
import {downloadedPercent} from '../../src/requests/requests';

describe('downloadedPercent', () => {
  it('is how much is done while downloading, and null otherwise', () => {
    expect(downloadedPercent({kind: 'downloading', percent: 52})).toBe(52);
    expect(downloadedPercent({kind: 'importing'})).toBeNull();
  });
});
