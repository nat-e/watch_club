import {describe, expect, it} from 'vitest';
import {
  duplicateQualityIndices,
  playlistName,
  type QualityLabels,
  type QualityLevel,
  qualityMenu,
  type StreamQualityLevel,
} from '../../src/playback/qualities';

const LABELS: QualityLabels = {
  original: 'Original',
  originalWithHeight: height => `Original (${height}p)`,
  auto: 'Auto',
  autoWithHeight: height => `Auto (${height}p)`,
};

function streamLevel(name: string, height: number, hasKnownCodec = true): StreamQualityLevel {
  return {
    url: `http://localhost:5000/api/media-files/file-1/stream/video/track-1/${name}.m3u8?token=abc`,
    height,
    hasKnownCodec,
  };
}

function menuLevel(id: string, name: string, height?: number, bitrate?: number): QualityLevel {
  return {
    id,
    url: `http://localhost:5000/api/media-files/file-1/stream/video/track-1/${name}.m3u8?token=abc`,
    height,
    bitrate,
  };
}

describe('duplicateQualityIndices', () => {
  it('drops the same-height H.264 copy when a 720p HEVC Original has a verified codec', () => {
    const levels = [
      streamLevel('original', 720),
      streamLevel('720p', 720),
      streamLevel('480p', 480),
    ];

    expect(duplicateQualityIndices(levels)).toEqual([1]);
  });

  it('keeps the same-height H.264 fallback when the Original omits CODECS (e.g. AV1)', () => {
    const levels = [
      streamLevel('original', 1080, /* hasKnownCodec= */ false),
      streamLevel('1080p', 1080),
      streamLevel('720p', 720),
    ];

    expect(duplicateQualityIndices(levels)).toEqual([]);
  });

  it('recognizes relative original playlist URLs and rejects unrelated paths', () => {
    expect(
      duplicateQualityIndices([
        {url: '/api/media-files/1/stream/video/2/original.m3u8', height: 720, hasKnownCodec: true},
        streamLevel('720p', 720),
      ]),
    ).toEqual([1]);

    expect(
      duplicateQualityIndices([
        {url: 'video/2/original.m3u8?token=xyz', height: 720, hasKnownCodec: true},
        streamLevel('720p', 720),
      ]),
    ).toEqual([1]);

    expect(
      duplicateQualityIndices([
        {url: 'video/2/not-original.m3u8', height: 720, hasKnownCodec: true},
        streamLevel('720p', 720),
      ]),
    ).toEqual([]);

    expect(
      duplicateQualityIndices([
        {url: '', height: 720, hasKnownCodec: true},
        streamLevel('720p', 720),
      ]),
    ).toEqual([]);
  });

  it('keeps every level when the browser filtered out an unsupported Original', () => {
    const levels = [streamLevel('720p', 720), streamLevel('480p', 480)];

    expect(duplicateQualityIndices(levels)).toEqual([]);
  });

  it('keeps every level for an H.264 1080p Original with lower rungs', () => {
    const levels = [
      streamLevel('original', 1080),
      streamLevel('720p', 720),
      streamLevel('480p', 480),
    ];

    expect(duplicateQualityIndices(levels)).toEqual([]);
  });

  it('keeps every level for a 4K HEVC Original with 1080p, 720p and 480p copies', () => {
    const levels = [
      streamLevel('original', 2160),
      streamLevel('1080p', 1080),
      streamLevel('720p', 720),
      streamLevel('480p', 480),
    ];

    expect(duplicateQualityIndices(levels)).toEqual([]);
  });

  it('keeps a single-quality stream untouched', () => {
    expect(duplicateQualityIndices([streamLevel('original', 480)])).toEqual([]);
  });

  it('returns multiple duplicates in descending order so hls.removeLevel stays aligned', () => {
    const levels = [
      streamLevel('720p', 720),
      streamLevel('original', 720),
      streamLevel('720p', 720),
    ];

    expect(duplicateQualityIndices(levels)).toEqual([2, 0]);
  });
});

describe('qualityMenu', () => {
  it('orders Auto first then highest height to lowest, and includes active height while Auto is selected', () => {
    const levels = [
      menuLevel('0', '480p', 480, 1_000_000),
      menuLevel('1', '720p', 720, 2_200_000),
      menuLevel('2', 'original', 1080, 5_000_000),
    ];

    expect(qualityMenu(levels, {selectedId: null, activeHeight: 720, labels: LABELS})).toEqual({
      options: [
        {id: null, label: 'Auto (720p)'},
        {id: '2', label: 'Original (1080p)'},
        {id: '1', label: '720p'},
        {id: '0', label: '480p'},
      ],
      selectedLabel: 'Auto (720p)',
    });
  });

  it('shows bare Auto when a manual Quality is selected and reports the manual Quality as selectedLabel', () => {
    const levels = [
      menuLevel('0', '480p', 480, 1_000_000),
      menuLevel('1', 'original', 720, 2_200_000),
    ];

    expect(qualityMenu(levels, {selectedId: '1', activeHeight: 720, labels: LABELS})).toEqual({
      options: [
        {id: null, label: 'Auto'},
        {id: '1', label: 'Original (720p)'},
        {id: '0', label: '480p'},
      ],
      selectedLabel: 'Original (720p)',
    });
  });

  it('shows bare Auto before an active height is known', () => {
    const levels = [menuLevel('0', 'original', 2160), menuLevel('1', '720p', 720)];

    expect(qualityMenu(levels, {selectedId: null, labels: LABELS}).selectedLabel).toBe('Auto');
    expect(
      qualityMenu(levels, {selectedId: null, activeHeight: 0, labels: LABELS}).selectedLabel,
    ).toBe('Auto');
  });

  it('places the Original ahead of another level at the same height, then higher bitrate first', () => {
    const levels = [
      menuLevel('0', '720p', 720, 1_500_000),
      menuLevel('1', '720p', 720, 2_500_000),
      menuLevel('2', 'original', 720, 900_000),
    ];

    expect(
      qualityMenu(levels, {selectedId: null, labels: LABELS}).options.map(option => option.id),
    ).toEqual([null, '2', '1', '0']);
  });

  it('falls back to bare Original for a height-less Original and ignores unrelated URLs', () => {
    const levels: QualityLevel[] = [
      {id: '0', url: 'video/1/original.m3u8'},
      {id: '1', url: 'video/1/not-original.m3u8', height: 720},
    ];

    expect(qualityMenu(levels, {selectedId: '0', labels: LABELS})).toEqual({
      options: [
        {id: null, label: 'Auto'},
        {id: '1', label: '720p'},
        {id: '0', label: 'Original'},
      ],
      selectedLabel: 'Original',
    });
  });
});

describe('playlistName', () => {
  it.each([
    ['/api/media-files/1/stream/audio/track-2.m3u8?token=a/b.m3u8', 'track-2'],
    ['http://localhost:5000/api/media-files/1/stream/subtitles/track-3.m3u8?token=t', 'track-3'],
    ['/api/media-files/1/stream/video/track-1/720p.m3u8?token=t', '720p'],
  ])('reads the track or the Quality that %s plays', (url, name) => {
    expect(playlistName(url)).toBe(name);
  });

  it('has none without a playlist, as for no subtitles', () => {
    expect(playlistName(undefined)).toBeNull();
    expect(playlistName('/api/media-files/1/stream/audio/track-2/0.m4s')).toBeNull();
  });
});
