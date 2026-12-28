import type {QualityChoice} from '@watchclub/api';
import {describe, expect, it} from 'vitest';
import {createI18n} from '../../src/l10n';
import {
  autoQualityLabel,
  duplicateQualityIndices,
  playlistName,
  type QualityMenuState,
  qualityLabel,
  qualityMenu,
  type StreamQualityLevel,
  type VideoRendition,
} from '../../src/playback/qualities';

const t = createI18n('en-US').getFixedT('en-US', 'core');

const ORIGINAL_4K: QualityChoice = {name: 'original', definition: '4k', height: 2160};
const ORIGINAL_1080P: QualityChoice = {name: 'original', definition: '1080p', height: 1080};
const ORIGINAL_720P: QualityChoice = {name: 'original', definition: '720p', height: 720};
const ORIGINAL_SD: QualityChoice = {name: 'original', definition: 'sd', height: 480};
const IN_1080P: QualityChoice = {name: '1080p', definition: '1080p', height: 1080};
const IN_720P: QualityChoice = {name: '720p', definition: '720p', height: 720};
const IN_480P: QualityChoice = {name: '480p', definition: 'sd', height: 480};

function urlOf(name: string): string {
  return `http://localhost:5000/api/media-files/file-1/stream/video/track-1/${name}.m3u8?token=abc`;
}

function streamLevel(name: string, hasKnownCodec = true): StreamQualityLevel {
  return {url: urlOf(name), hasKnownCodec};
}

function rendition(id: string, name: string): VideoRendition {
  return {id, url: urlOf(name)};
}

/** Returns the Quality as a server that doesn't give Definitions yet describes it. */
function withoutDefinition(quality: QualityChoice): QualityChoice {
  const {definition: _, ...olderQuality} = quality;
  // biome-ignore lint/nursery/noUnsafeTypeAssertion: the mobile app also talks to older servers
  return olderQuality as QualityChoice;
}

describe('qualityLabel', () => {
  it.each([
    [ORIGINAL_4K, 'Original (4K)'],
    [ORIGINAL_1080P, 'Original (1080p)'],
    [ORIGINAL_SD, 'Original (SD)'],
    [IN_720P, '720p'],
    [IN_480P, '480p'],
    [withoutDefinition(ORIGINAL_1080P), 'Original'],
  ])('names %o', (quality, label) => {
    expect(qualityLabel(quality, t)).toBe(label);
  });
});

describe('autoQualityLabel', () => {
  it.each([
    [ORIGINAL_4K, 'original', 'Auto (4K)'],
    [ORIGINAL_SD, 'original', 'Auto (SD)'],
    [withoutDefinition(ORIGINAL_1080P), 'original', 'Auto'],
    [ORIGINAL_4K, '480p', 'Auto (480p)'],
  ])('with %o, says that it plays %s', (original, playingName, label) => {
    expect(autoQualityLabel([original, IN_720P, IN_480P], urlOf(playingName), t)).toBe(label);
  });

  it('is bare when no known Quality plays', () => {
    const qualities = [ORIGINAL_1080P, IN_720P];

    expect(autoQualityLabel(qualities, urlOf('480p'), t)).toBe('Auto');
    expect(autoQualityLabel(qualities, null, t)).toBe('Auto');
  });
});

describe('duplicateQualityIndices', () => {
  it('drops the H.264 copy of an Original that the browser plays, wherever it is', () => {
    const levels = [streamLevel('480p'), streamLevel('720p'), streamLevel('original')];

    expect(duplicateQualityIndices(levels, [ORIGINAL_720P, IN_720P, IN_480P])).toEqual([1]);
  });

  it('drops the only copy of a small Original, though their names differ', () => {
    const levels = [streamLevel('original'), streamLevel('480p')];

    expect(duplicateQualityIndices(levels, [ORIGINAL_SD, IN_480P])).toEqual([1]);
  });

  it('keeps the copy when the Original has an unknown codec, such as AV1', () => {
    const levels = [
      streamLevel('original', /* hasKnownCodec= */ false),
      streamLevel('720p'),
      streamLevel('480p'),
    ];

    expect(duplicateQualityIndices(levels, [ORIGINAL_720P, IN_720P, IN_480P])).toEqual([]);
  });

  it("keeps the copy when the browser doesn't play the Original", () => {
    const levels = [streamLevel('720p'), streamLevel('480p')];

    expect(duplicateQualityIndices(levels, [ORIGINAL_720P, IN_720P, IN_480P])).toEqual([]);
  });

  it('keeps every Quality below the Original', () => {
    const levels = [streamLevel('original'), streamLevel('1080p'), streamLevel('720p')];

    expect(duplicateQualityIndices(levels, [ORIGINAL_4K, IN_1080P, IN_720P])).toEqual([]);
  });

  it.each([
    ['null', (quality: QualityChoice): QualityChoice => ({...quality, definition: null})],
    ['missing', withoutDefinition],
  ])(
    'keeps every Quality when their Definitions are %s, from an older server',
    (_, asOlderServer) => {
      const levels = [streamLevel('original'), streamLevel('720p'), streamLevel('480p')];
      const qualities = [ORIGINAL_720P, IN_720P, IN_480P].map(quality => asOlderServer(quality));

      expect(duplicateQualityIndices(levels, qualities)).toEqual([]);
    },
  );
});

describe('qualityMenu', () => {
  const qualities = [ORIGINAL_1080P, IN_720P, IN_480P];
  // The player's own order, by bit rate
  const renditions = [rendition('0', '480p'), rendition('1', '720p'), rendition('2', 'original')];

  it('lists Auto with what it plays, then the Qualities in the order of the server', () => {
    expect(qualityMenu(qualities, {renditions, selectedId: null, activeId: '2'}, t)).toEqual({
      options: [
        {id: null, label: 'Auto (1080p)'},
        {id: '2', label: 'Original (1080p)'},
        {id: '1', label: '720p'},
        {id: '0', label: '480p'},
      ],
      selectedLabel: 'Auto (1080p)',
    });
  });

  it('shows bare Auto while a Quality is selected, which is the selected label', () => {
    const menu = qualityMenu(qualities, {renditions, selectedId: '1', activeId: '1'}, t);

    expect(menu.options[0]?.label).toBe('Auto');
    expect(menu.selectedLabel).toBe('720p');
  });

  it('shows bare Auto until something plays', () => {
    expect(qualityMenu(qualities, {renditions, selectedId: null}, t).selectedLabel).toBe('Auto');
  });

  it("leaves out the Qualities that the player doesn't have", () => {
    const state: QualityMenuState = {renditions: [rendition('0', '480p')], selectedId: null};

    expect(qualityMenu(qualities, state, t).options.map(({label}) => label)).toEqual([
      'Auto',
      '480p',
    ]);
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
