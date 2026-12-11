import {describe, expect, it} from 'vitest';
import {
  duplicateQualityIndices,
  formatAutoQualityLabel,
  formatQualityLabel,
  isOriginalQualityUrl,
  orderQualityOptions,
  type QualityLabels,
  type StreamQualityLevel,
} from '../../src/playback/qualities';

const LABELS: QualityLabels = {
  original: 'Original',
  originalWithHeight: height => `Original (${height}p)`,
  auto: 'Auto',
  autoWithHeight: height => `Auto (${height}p)`,
};

function level(name: string, height: number, bitrate?: number): StreamQualityLevel {
  return {
    url: `http://localhost:5000/api/media-files/file-1/stream/video/track-1/${name}.m3u8?token=abc`,
    height,
    bitrate,
  };
}

describe('isOriginalQualityUrl', () => {
  it('recognizes absolute and relative original playlist URLs with query tokens', () => {
    expect(
      isOriginalQualityUrl(
        'http://localhost:5000/api/media-files/1/stream/video/2/original.m3u8?token=xyz',
      ),
    ).toBe(true);
    expect(isOriginalQualityUrl('/api/media-files/1/stream/video/2/original.m3u8')).toBe(true);
    expect(isOriginalQualityUrl('video/2/original.m3u8?token=xyz')).toBe(true);
  });

  it('rejects re-encoded quality URLs and unrelated paths', () => {
    expect(
      isOriginalQualityUrl(
        'http://localhost:5000/api/media-files/1/stream/video/2/720p.m3u8?token=xyz',
      ),
    ).toBe(false);
    expect(isOriginalQualityUrl('video/2/not-original.m3u8')).toBe(false);
    expect(isOriginalQualityUrl('')).toBe(false);
  });
});

describe('duplicateQualityIndices', () => {
  it('drops the same-height H.264 copy when a 720p HEVC Original is playable', () => {
    const levels = [level('original', 720), level('720p', 720), level('480p', 480)];

    expect(duplicateQualityIndices(levels)).toEqual([1]);
  });

  it('keeps every level when the browser filtered out an unsupported Original', () => {
    const levels = [level('720p', 720), level('480p', 480)];

    expect(duplicateQualityIndices(levels)).toEqual([]);
  });

  it('keeps every level for an H.264 1080p Original with lower rungs', () => {
    const levels = [level('original', 1080), level('720p', 720), level('480p', 480)];

    expect(duplicateQualityIndices(levels)).toEqual([]);
  });

  it('keeps every level for a 4K HEVC Original with 1080p, 720p and 480p copies', () => {
    const levels = [
      level('original', 2160),
      level('1080p', 1080),
      level('720p', 720),
      level('480p', 480),
    ];

    expect(duplicateQualityIndices(levels)).toEqual([]);
  });

  it('keeps a single-quality stream untouched', () => {
    expect(duplicateQualityIndices([level('original', 480)])).toEqual([]);
  });

  it('returns multiple duplicates in descending order so hls.removeLevel stays aligned', () => {
    const levels = [level('720p', 720), level('original', 720), level('720p', 720)];

    expect(duplicateQualityIndices(levels)).toEqual([2, 0]);
  });
});

describe('orderQualityOptions', () => {
  it('keeps Auto first and sorts renditions from highest height to lowest', () => {
    const options = [{value: 'auto'}, {value: '0'}, {value: '1'}, {value: '2'}];
    const levelsById = new Map<string, StreamQualityLevel>([
      ['0', level('480p', 480, 1_000_000)],
      ['1', level('720p', 720, 2_200_000)],
      ['2', level('original', 1080, 5_000_000)],
    ]);

    expect(orderQualityOptions(options, levelsById).map(option => option.value)).toEqual([
      'auto',
      '2',
      '1',
      '0',
    ]);
  });

  it('places the Original ahead of another level at the same height, then higher bitrate first', () => {
    const options = [{value: 'auto'}, {value: '0'}, {value: '1'}, {value: '2'}];
    const levelsById = new Map<string, StreamQualityLevel>([
      ['0', level('720p', 720, 1_500_000)],
      ['1', level('720p', 720, 2_500_000)],
      ['2', level('original', 720, 900_000)],
    ]);

    expect(orderQualityOptions(options, levelsById).map(option => option.value)).toEqual([
      'auto',
      '2',
      '1',
      '0',
    ]);
  });
});

describe('formatQualityLabel', () => {
  it('labels a playable Original with its height', () => {
    expect(formatQualityLabel(level('original', 720), LABELS)).toBe('Original (720p)');
    expect(formatQualityLabel(level('original', 1080), LABELS)).toBe('Original (1080p)');
    expect(formatQualityLabel(level('original', 2160), LABELS)).toBe('Original (2160p)');
  });

  it('falls back to bare Original when height is missing', () => {
    expect(formatQualityLabel({url: 'video/1/original.m3u8'}, LABELS)).toBe('Original');
  });

  it('labels re-encoded levels by height only', () => {
    expect(formatQualityLabel(level('720p', 720), LABELS)).toBe('720p');
    expect(formatQualityLabel(level('480p', 480), LABELS)).toBe('480p');
  });
});

describe('formatAutoQualityLabel', () => {
  it('includes the active height without nested parentheses', () => {
    expect(formatAutoQualityLabel(LABELS, 720)).toBe('Auto (720p)');
    expect(formatAutoQualityLabel(LABELS, 1080)).toBe('Auto (1080p)');
  });

  it('shows bare Auto before an active height is known', () => {
    expect(formatAutoQualityLabel(LABELS)).toBe('Auto');
    expect(formatAutoQualityLabel(LABELS, 0)).toBe('Auto');
  });
});
