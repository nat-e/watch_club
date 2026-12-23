import type {PlaybackMedia, TvPlayback} from '@watchclub/api';
import {describe, expect, it} from 'vitest';
import {createI18n} from '../../src/l10n';
import {
  formatPosition,
  playingTitles,
  positionNow,
  qualityChoices,
} from '../../src/playback-sessions/remote';

const t = createI18n('en-US', 'test', {'en-US': {}, 'fr-FR': {}}).getFixedT('en-US', 'core');

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
const EPISODE: PlaybackMedia = {
  id: 'media',
  title: 'The Umbrella',
  group_number: 1,
  number_in_group: 3,
};
const MOVIE: PlaybackMedia = {id: 'media', title: null, group_number: null, number_in_group: null};

const PLAYING: TvPlayback = {
  tv_name: 'Living Room',
  content: {id: 'content', content_type: 'tv_show', external_id: '9000004', title: 'Corner Booth'},
  media: EPISODE,
  media_file_id: 'file',
  parts: [],
  image: null,
  duration_seconds: 1200,
  position_seconds: 60,
  is_paused: false,
  audio_tracks: [],
  audio_track_id: null,
  text_tracks: [],
  text_track_id: null,
  qualities: [
    {name: 'original', height: 1080},
    {name: '720p', height: 720},
  ],
  quality: null,
};
// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case

describe('positionNow', () => {
  const known = {seconds: 60, at: 10_000};

  it('moves on from where the TV was, up to the end', () => {
    expect(positionNow(known, PLAYING, 17_500)).toBe(67.5);
    expect(positionNow(known, PLAYING, 10_000_000)).toBe(1200);
  });

  it('stays there while the TV is paused, and before a clock that ticks late', () => {
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    expect(positionNow(known, {...PLAYING, is_paused: true}, 17_500)).toBe(60);
    expect(positionNow(known, PLAYING, 9_500)).toBe(60);
  });
});

describe('playingTitles', () => {
  const numberedPart = (number: number) => `Part ${number}`;

  it('names an Episode by its title, then its TV Show, number and Parts', () => {
    const parts = [{number: 2, name: null}];

    expect(playingTitles('Corner Booth', {media: EPISODE, parts}, numberedPart)).toEqual({
      title: 'The Umbrella',
      subtitle: 'Corner Booth · S01E03 · Part 2',
      oneLine: 'Corner Booth · S01E03 · Part 2',
    });
  });

  it('names an Episode without a title by its number', () => {
    const media = {...EPISODE, title: null};

    expect(playingTitles('Corner Booth', {media, parts: []}, numberedPart).title).toBe('S01E03');
  });

  it('names another Content on one line, with the Parts that several files hold', () => {
    const parts = [{number: 1, name: 'Main Card'}];

    expect(
      playingTitles('Toro Ávila vs Edgar Lindholm', {media: MOVIE, parts}, numberedPart),
    ).toEqual({
      title: 'Toro Ávila vs Edgar Lindholm · Main Card',
      subtitle: null,
      oneLine: 'Toro Ávila vs Edgar Lindholm · Main Card',
    });
  });
});

describe('qualityChoices', () => {
  const send = async () => true;

  it('offers Auto, then the Qualities', () => {
    const {options, selectedId} = qualityChoices({...PLAYING, quality: '720p'}, send, t);

    expect(options.map(option => option.label)).toEqual(['Auto', 'Original (1080p)', '720p']);
    expect(selectedId).toBe('720p');
  });

  it('shows the only Quality as the one that plays', () => {
    const original = {name: 'original', height: 480};
    const {options, selectedId} = qualityChoices({...PLAYING, qualities: [original]}, send, t);

    expect(options).toEqual([{id: 'original', label: 'Original (480p)'}]);
    expect(selectedId).toBe('original');
  });
});

describe('formatPosition', () => {
  it.each([
    [0, '0:00'],
    [59.9, '0:59'],
    [754, '12:34'],
    [3723, '1:02:03'],
  ])('writes %d seconds as %s', (seconds, clock) => {
    expect(formatPosition(seconds)).toBe(clock);
  });
});
