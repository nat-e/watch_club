import type {PlaybackMedia, PlaybackPart, TvPlayback} from '@watchclub/api';
import type {SetStateAction} from 'react';
import {beforeEach, describe, expect, it} from 'vitest';
import {createI18n} from '../../src/l10n';
import {
  formatPosition,
  type KnownPosition,
  playingTitles,
  positionNow,
  qualityChoices,
  seekTv,
} from '../../src/playback-sessions/remote';

const t = createI18n('en-US', 'test', {'en-US': {}, 'fr-FR': {}}).getFixedT('en-US', 'core');

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
const EPISODE: PlaybackMedia = {
  id: 'media',
  title: 'The One with the Thumb',
  group_number: 1,
  number_in_group: 3,
};
const MOVIE: PlaybackMedia = {id: 'media', title: null, group_number: null, number_in_group: null};

const PLAYING: TvPlayback = {
  tv_name: 'Living Room',
  content: {id: 'content', content_type: 'tv_show', external_id: '1668', title: 'Friends'},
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

describe('seekTv', () => {
  /** The position that the Remote shows until the TV says where it is, as `useState` keeps it. */
  let seekedTo: KnownPosition | null;
  const setSeekedTo = (update: SetStateAction<KnownPosition | null>) => {
    seekedTo = typeof update === 'function' ? update(seekedTo) : update;
  };

  beforeEach(() => {
    seekedTo = null;
  });

  it('shows the position at once, and keeps it once it reached the TV', async () => {
    const seeking = seekTv(90, async () => true, setSeekedTo);

    expect(seekedTo?.seconds).toBe(90);
    await seeking;
    expect(seekedTo?.seconds).toBe(90);
  });

  it('forgets a position that did not reach the TV', async () => {
    await seekTv(90, async () => false, setSeekedTo);

    expect(seekedTo).toBeNull();
  });

  it('keeps a newer position when the one before fails', async () => {
    let failFirst: () => void = () => undefined;
    const firstSend = new Promise<boolean>(resolve => {
      failFirst = () => {
        resolve(false);
      };
    });

    const firstSeek = seekTv(90, () => firstSend, setSeekedTo);
    await seekTv(100, async () => true, setSeekedTo);
    failFirst();
    await firstSeek;

    expect(seekedTo?.seconds).toBe(100);
  });
});

describe('playingTitles', () => {
  const namePart = (part: PlaybackPart) => part.name ?? `Part ${part.number}`;

  it('names an Episode by its title, then its TV Show, number and Parts', () => {
    const parts = [{number: 2, name: null}];

    expect(playingTitles('Friends', {media: EPISODE, parts}, namePart)).toEqual({
      title: 'The One with the Thumb',
      subtitle: 'Friends · S01E03 · Part 2',
      oneLine: 'Friends · S01E03 · Part 2',
    });
  });

  it('names an Episode without a title by its number', () => {
    const media = {...EPISODE, title: null};

    expect(playingTitles('Friends', {media, parts: []}, namePart).title).toBe('S01E03');
  });

  it('names another Content on one line, with the Parts that several files hold', () => {
    const parts = [{number: 1, name: 'Main Card'}];

    expect(playingTitles('UFC 300', {media: MOVIE, parts}, namePart)).toEqual({
      title: 'UFC 300 · Main Card',
      subtitle: null,
      oneLine: 'UFC 300 · Main Card',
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
