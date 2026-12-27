import type {NeighboringFile, Playback, PlaybackMedia, PlaybackPart} from '@watchclub/api';
import {describe, expect, it} from 'vitest';
import {
  formatPosition,
  neighboringFileName,
  parsePosition,
  playingTracksByName,
} from '../../src/playback/player';

/** Returns an Episode of season 6, whose number identifies it. */
function episode(number: number): PlaybackMedia {
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  return {id: `episode-${number}`, title: null, group_number: 6, number_in_group: number};
}

/** Returns what the Player plays: a Media File that holds these Media. */
function playing(media: PlaybackMedia[]): Playback {
  return {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    media_file_id: 'playing',
    stream_url: '/api/media-files/playing/stream/main.m3u8?token=t',
    content: {
      id: 'content',
      content_type: 'tv_show',
      external_id: '9000004',
      title: 'Corner Booth',
    },
    media,
    parts: [],
    start_seconds: 0,
    markers: [],
    audio_tracks: [],
    text_tracks: [],
    previous: null,
    next: null,
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  };
}

function neighbor(media: PlaybackMedia[], parts: PlaybackPart[] = []): NeighboringFile {
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  return {media_file_id: 'neighbor', media, parts};
}

/** Says "Part 2" as the Player's English does. */
function numberedPart(number: number): string {
  return `Part ${number}`;
}

describe('neighboringFileName', () => {
  it('names the other Parts of the Media playing', () => {
    const parts: PlaybackPart[] = [
      {number: 2, name: 'Main Card'},
      {number: 3, name: null},
    ];

    const name = neighboringFileName(
      neighbor([episode(15)], parts),
      playing([episode(15)]),
      numberedPart,
    );

    expect(name).toBe('Main Card, Part 3');
  });

  it('names the TV Show Episodes of another Media, whichever Part it starts with', () => {
    const nameAfter = (media: PlaybackMedia[], parts?: PlaybackPart[]) =>
      neighboringFileName(neighbor(media, parts), playing([episode(15)]), numberedPart);

    expect(nameAfter([episode(16)], [{number: 1, name: null}])).toBe('S06E16');
    expect(nameAfter([episode(16), episode(17)])).toBe('S06E16–E17');
  });

  it('names the Content when the Media File holds the whole of a Movie', () => {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    const movie: PlaybackMedia = {
      id: 'movie',
      title: null,
      group_number: null,
      number_in_group: null,
    };
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case

    expect(neighboringFileName(neighbor([movie]), playing([movie]), numberedPart)).toBe(
      'Corner Booth',
    );
  });
});

describe('playingTracksByName', () => {
  const stream = {
    audioTracks: [
      {
        id: 'audio-en',
        name: 'English - Original',
        // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
        forced_text_track: {id: 'forced-en', name: 'English (forced)'},
      },
      // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
      {id: 'audio-en-2', name: 'English 2 - Original', forced_text_track: null},
    ],
    textTracks: [{id: 'text-en', name: 'English'}],
  };
  const ids = (audio: string | null, text: string | null) => ({
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    audio_track_id: audio,
    text_track_id: text,
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  });

  it('finds the tracks of each kind', () => {
    expect(
      playingTracksByName(stream, {audio: 'English 2 - Original', subtitles: 'English'}),
    ).toEqual(ids('audio-en-2', 'text-en'));
    expect(playingTracksByName(stream, {audio: 'English - Original', subtitles: null})).toEqual(
      ids('audio-en', null),
    );
  });

  it('reads forced subtitles as Off', () => {
    expect(
      playingTracksByName(stream, {audio: 'English - Original', subtitles: 'English (forced)'}),
    ).toEqual(ids('audio-en', null));
  });

  it("keeps the subtitles, or Off, when the player can't name the Audio Track", () => {
    expect(playingTracksByName(stream, {audio: null, subtitles: 'English'})).toEqual(
      ids(null, 'text-en'),
    );
    expect(playingTracksByName(stream, {audio: null, subtitles: null})).toEqual(ids(null, null));
  });
});

describe('parsePosition', () => {
  it.each([
    [2537, 2537],
    ['2537', 2537],
    [0, 0],
    ['0', 0],
    [1.5, 1.5],
  ])('reads %o as %d', (value, seconds) => {
    expect(parsePosition(value)).toBe(seconds);
  });

  it.each([
    -1,
    '-1',
    Number.NaN,
    Number.POSITIVE_INFINITY,
    'soon',
    '',
    ' ',
    null,
    undefined,
    true,
    [5],
  ])('ignores %o', value => {
    expect(parsePosition(value)).toBeUndefined();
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
