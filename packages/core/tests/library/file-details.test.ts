import type {Version} from '@watchclub/api';
import {describe, expect, it} from 'vitest';
import {formatSize, videoFileDetails} from '../../src/library/file-details';

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
const IN_4K: Version = {
  media_file_id: 'in-4k',
  file_name: 'The Paper Comet (2001) - 2160p.mkv',
  definition: '4k',
  is_hdr: true,
  size: 48_200_000_000,
  audio_languages: ['en', 'fr'],
};
const IN_SD: Version = {
  media_file_id: 'in-sd',
  file_name: 'The Paper Comet (2001).avi',
  definition: 'sd',
  is_hdr: false,
  size: 350_000_000,
  audio_languages: [],
};
// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case

describe('videoFileDetails', () => {
  it("writes them in the app's language", () => {
    expect(videoFileDetails(IN_4K, 'en-US')).toEqual({
      name: '4K HDR',
      audioLanguages: 'English, French',
      size: '48.2 GB',
      fileName: 'The Paper Comet (2001) - 2160p.mkv',
    });
    const inFrench = videoFileDetails(IN_4K, 'fr-FR');
    expect(inFrench.audioLanguages).toBe('Anglais, français');
    expect(inFrench.size).toMatch(/^48,2\sGo$/);
  });

  it('leaves out HDR and the languages that a file does not have', () => {
    expect(videoFileDetails(IN_SD, 'en-US')).toMatchObject({
      name: 'SD',
      audioLanguages: '',
      size: '350 MB',
    });
  });
});

describe('formatSize', () => {
  it('writes the size in the largest unit it has one of', () => {
    expect(formatSize(48_200_000_000, 'en-US')).toBe('48.2 GB');
    expect(formatSize(1_000_000, 'en-US')).toBe('1 MB');
    expect(formatSize(42_400, 'en-US')).toBe('42.4 kB');
  });
});
