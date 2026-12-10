import type {Media, PlaybackPart, PlaybackResponse} from '@watchclub/api';
import {describe, expect, it} from 'vitest';
import {firstMediaToPlay, playerSubtitle, toPlay} from '../../src/playback/player';

/** Returns a Media of a Content, in the Library or not, and nothing else. */
function media(
  id: string,
  season: number | null,
  numberInGroup: number | null,
  isInLibrary: boolean,
): Media {
  return {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    id,
    group_number: season,
    number_in_group: numberInGroup,
    title: null,
    overview: null,
    image: null,
    release_date: null,
    runtime_seconds: null,
    is_in_library: isInLibrary,
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  };
}

/** Returns what the Player plays for a TV Show Episode, its Media Files holding the Parts given. */
function playback(options: {
  parts?: number[][];
  numberInGroup?: number | null;
  previousMediaId?: string | null;
  nextMediaId?: string | null;
}): PlaybackResponse {
  const parts = options.parts ?? [[1]];
  return {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    content: {id: 'content', content_type: 'tv_show', external_id: '1668', title: 'Friends'},
    media: {
      id: 'media',
      title: 'The One',
      group_number: 6,
      number_in_group: options.numberInGroup === undefined ? 15 : options.numberInGroup,
    },
    media_files: parts.map((fileParts, index) => ({
      media_file_id: `file-${index}`,
      stream_url: `/api/media-files/file-${index}/stream/main.m3u8?token=t`,
      parts: fileParts.map(number => ({number, name: null})),
    })),
    previous_media_id: options.previousMediaId ?? null,
    next_media_id: options.nextMediaId ?? null,
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  };
}

/** Names a Part as the Player's English does. */
function namePart(part: PlaybackPart): string {
  return part.name ?? `Part ${part.number}`;
}

describe('firstMediaToPlay', () => {
  it('plays the first Media in the Library, such as a TV Show Episode', () => {
    const episodes = [media('1', 1, 1, false), media('2', 1, 2, true), media('3', 1, 3, true)];

    expect(firstMediaToPlay(episodes)?.id).toBe('2');
  });

  it('plays a special only when no season has an Episode in the Library', () => {
    const special = media('special', 0, 1, true);

    expect(firstMediaToPlay([special, media('1', 1, 1, true)])?.id).toBe('1');
    expect(firstMediaToPlay([special, media('1', 1, 1, false)])?.id).toBe('special');
  });

  it('plays nothing when no Media File holds a Part', () => {
    expect(firstMediaToPlay([media('1', 1, 1, false)])).toBeUndefined();
  });
});

describe('toPlay', () => {
  it('plays the Media File beside the one playing', () => {
    const parts = playback({parts: [[1], [2]]});

    expect(toPlay(parts, 0, 'next')).toEqual({kind: 'mediaFile', index: 1});
    expect(toPlay(parts, 1, 'previous')).toEqual({kind: 'mediaFile', index: 0});
  });

  it('plays the TV Show Episode beside the Media after its last Media File', () => {
    const episode = playback({
      parts: [[1], [2]],
      previousMediaId: 'before',
      nextMediaId: 'after',
    });

    expect(toPlay(episode, 1, 'next')).toEqual({kind: 'media', mediaId: 'after'});
    expect(toPlay(episode, 0, 'previous')).toEqual({kind: 'media', mediaId: 'before'});
  });

  it('plays nothing at the ends of the Library', () => {
    const movie = playback({});

    expect(toPlay(movie, 0, 'next')).toBeUndefined();
    expect(toPlay(movie, 0, 'previous')).toBeUndefined();
  });
});

describe('playerSubtitle', () => {
  it('names the TV Show Episode and the Part playing', () => {
    const episode = playback({parts: [[1], [2]]});

    expect(playerSubtitle(episode, 1, namePart)).toBe('S06E15 · Part 2');
  });

  it('names every Part of a Media File that holds several', () => {
    const event = playback({parts: [[1, 2]], numberInGroup: null});

    expect(playerSubtitle(event, 0, namePart)).toBe('Part 1 · Part 2');
  });

  it('leaves out the Part of a Media that has only one', () => {
    expect(playerSubtitle(playback({}), 0, namePart)).toBe('S06E15');
    expect(playerSubtitle(playback({numberInGroup: null}), 0, namePart)).toBeNull();
  });
});
