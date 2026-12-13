import type {
  Availability,
  PlaybackMediaFileResponse,
  PlaybackPart,
  PlaybackResponse,
} from '@watchclub/api';
import {describe, expect, it} from 'vitest';
import {
  mediaFilePlaying,
  mediaToPlay,
  playerSubtitle,
  toPlayBeside,
} from '../../src/playback/player';

// biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
const IN_LIBRARY: Availability = {kind: 'in_library', media_id: 'media-1'};

/**
 * Returns what the Player plays for S06E15 of Friends, its Media Files holding the Part numbers
 * given, one file per list.
 */
function episodePlayback(options: {
  files?: number[][];
  previousMediaId?: string;
  nextMediaId?: string;
}): PlaybackResponse {
  return {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    content: {id: 'content', content_type: 'tv_show', external_id: '1668', title: 'Friends'},
    media: {id: 'media', title: 'The One', group_number: 6, number_in_group: 15},
    media_files: mediaFiles(options.files ?? [[1]]),
    previous_media_id: options.previousMediaId ?? null,
    next_media_id: options.nextMediaId ?? null,
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  };
}

/** Returns what the Player plays for a Movie, its Media Files holding the Part numbers given. */
function moviePlayback(files: number[][]): PlaybackResponse {
  return {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    content: {id: 'content', content_type: 'movie', external_id: '550', title: 'Fight Club'},
    media: {id: 'media', title: null, group_number: null, number_in_group: null},
    media_files: mediaFiles(files),
    previous_media_id: null,
    next_media_id: null,
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  };
}

/** Returns a Media File per list of Part numbers, named after its place: `file-0`, `file-1`… */
function mediaFiles(files: number[][]): PlaybackMediaFileResponse[] {
  return files.map((parts, index) => ({
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    media_file_id: `file-${index}`,
    stream_url: `/api/media-files/file-${index}/stream/main.m3u8?token=t`,
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
    parts: parts.map(number => ({number, name: null})),
  }));
}

/** Returns the Media File at this place among the Playback's, which the test knows is there. */
function fileOf(playback: PlaybackResponse, index: number): PlaybackMediaFileResponse {
  const file = playback.media_files[index];
  if (file === undefined) {
    throw new Error(`this Playback has no Media File ${index}`);
  }
  return file;
}

/** Names a Part as the Player's English does. */
function namePart(part: PlaybackPart): string {
  return part.name ?? `Part ${part.number}`;
}

describe('mediaToPlay', () => {
  it('is the Media the API names for a Content in the Library', () => {
    expect(mediaToPlay(IN_LIBRARY, 'movie')).toBe('media-1');
    expect(mediaToPlay(IN_LIBRARY, 'tv_show')).toBe('media-1');
    expect(mediaToPlay(IN_LIBRARY, 'sports_event')).toBe('media-1');
  });

  it('is none for a Book, which Users read instead', () => {
    expect(mediaToPlay(IN_LIBRARY, 'book')).toBeNull();
  });

  it('is none for a Content that is not in the Library', () => {
    expect(mediaToPlay({kind: 'requestable'}, 'movie')).toBeNull();
  });
});

describe('mediaFilePlaying', () => {
  it('plays the Media File the Player picked', () => {
    const episode = episodePlayback({files: [[1], [2]]});

    expect(mediaFilePlaying(episode, 'file-1')?.media_file_id).toBe('file-1');
  });

  it('plays the first Media File when the Player picked none of the Media’s', () => {
    const episode = episodePlayback({files: [[1], [2]]});

    expect(mediaFilePlaying(episode, null)?.media_file_id).toBe('file-0');
    expect(mediaFilePlaying(episode, 'another-episodes-file')?.media_file_id).toBe('file-0');
  });
});

describe('toPlayBeside', () => {
  it('plays the Media File beside the one playing', () => {
    const episode = episodePlayback({files: [[1], [2]]});

    expect(toPlayBeside(episode, fileOf(episode, 0), 'next')).toEqual({
      kind: 'mediaFile',
      mediaFileId: 'file-1',
    });
    expect(toPlayBeside(episode, fileOf(episode, 1), 'previous')).toEqual({
      kind: 'mediaFile',
      mediaFileId: 'file-0',
    });
  });

  it('plays the TV Show Episode beside the Media after its last Media File', () => {
    const episode = episodePlayback({
      files: [[1], [2]],
      previousMediaId: 'before',
      nextMediaId: 'after',
    });

    expect(toPlayBeside(episode, fileOf(episode, 1), 'next')).toEqual({
      kind: 'media',
      mediaId: 'after',
    });
    expect(toPlayBeside(episode, fileOf(episode, 0), 'previous')).toEqual({
      kind: 'media',
      mediaId: 'before',
    });
  });

  it('plays nothing at the ends of the Library', () => {
    const episode = episodePlayback({});

    expect(toPlayBeside(episode, fileOf(episode, 0), 'next')).toBeUndefined();
    expect(toPlayBeside(episode, fileOf(episode, 0), 'previous')).toBeUndefined();
  });

  it('plays nothing beside a Media File that isn’t the Playback’s', () => {
    const episode = episodePlayback({files: [[1]], nextMediaId: 'after'});
    const anotherEpisodesFile: PlaybackMediaFileResponse = {
      ...fileOf(episode, 0),
      // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
      media_file_id: 'another-episodes-file',
    };

    expect(toPlayBeside(episode, anotherEpisodesFile, 'next')).toBeUndefined();
  });
});

describe('playerSubtitle', () => {
  it('names the TV Show Episode and the Part playing', () => {
    const episode = episodePlayback({files: [[1], [2]]});

    expect(playerSubtitle(episode, fileOf(episode, 1), namePart)).toBe('S06E15 · Part 2');
  });

  it('names every Part a Media File holds', () => {
    const movie = moviePlayback([[1, 2], [3]]);

    expect(playerSubtitle(movie, fileOf(movie, 0), namePart)).toBe('Part 1, Part 2');
  });

  it('names no Part when the Media File playing holds them all', () => {
    const episode = episodePlayback({});
    const movie = moviePlayback([[1, 2]]);

    expect(playerSubtitle(episode, fileOf(episode, 0), namePart)).toBe('S06E15');
    expect(playerSubtitle(movie, fileOf(movie, 0), namePart)).toBeNull();
  });
});
