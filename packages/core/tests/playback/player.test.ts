import type {
  Availability,
  Playback,
  PlaybackEpisode,
  PlaybackMediaFile,
  PlaybackPart,
} from '@watchclub/api';
import {describe, expect, it} from 'vitest';
import {mediaToPlay, playbackStep} from '../../src/playback/player';

// biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
const IN_LIBRARY: Availability = {kind: 'in_library', media_id: 'media-1'};

/**
 * Returns what the Player plays for S06E15 of Friends, its Media Files holding the Part numbers
 * given, one file per list.
 */
function episodePlayback(options: {
  files?: PlaybackPart[][];
  previousEpisode?: PlaybackEpisode;
  nextEpisode?: PlaybackEpisode;
}): Playback {
  return {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    content: {id: 'content', content_type: 'tv_show', external_id: '1668', title: 'Friends'},
    media: {id: 'media', title: 'The One', group_number: 6, number_in_group: 15},
    media_files: mediaFiles(options.files ?? [[part(1)]]),
    previous_episode: options.previousEpisode ?? null,
    next_episode: options.nextEpisode ?? null,
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  };
}

/** Returns what the Player plays for a Movie, its Media Files holding the Parts given. */
function moviePlayback(files: PlaybackPart[][]): Playback {
  return {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    content: {id: 'content', content_type: 'movie', external_id: '550', title: 'Fight Club'},
    media: {id: 'media', title: null, group_number: null, number_in_group: null},
    media_files: mediaFiles(files),
    previous_episode: null,
    next_episode: null,
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  };
}

/** Returns a Part with its number and optional Source name. */
function part(number: number, name: string | null = null): PlaybackPart {
  return {number, name};
}

/** Returns a Media File per list of Parts, named after its place: `file-0`, `file-1`… */
function mediaFiles(files: PlaybackPart[][]): PlaybackMediaFile[] {
  return files.map((parts, index) => ({
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    media_file_id: `file-${index}`,
    stream_url: `/api/media-files/file-${index}/stream/main.m3u8?token=t`,
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
    parts,
  }));
}

/** Names a Part as the Player's English does. */
function namePart(playbackPart: PlaybackPart): string {
  return playbackPart.name ?? `Part ${playbackPart.number}`;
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

describe('playbackStep', () => {
  it('returns undefined when the Playback has no Media File', () => {
    expect(playbackStep(moviePlayback([]), null, namePart)).toBeUndefined();
  });

  it('plays the picked Media File, else the first', () => {
    const episode = episodePlayback({files: [[part(1)], [part(2)]]});

    expect(playbackStep(episode, 'file-1', namePart)?.mediaFile.media_file_id).toBe('file-1');
    expect(playbackStep(episode, null, namePart)?.mediaFile.media_file_id).toBe('file-0');
    expect(playbackStep(episode, 'another-episodes-file', namePart)?.mediaFile.media_file_id).toBe(
      'file-0',
    );
  });

  it('moves to the Media File beside the one playing, named after its Parts', () => {
    const episode = episodePlayback({files: [[part(1)], [part(2, 'Main Card'), part(3)]]});

    expect(playbackStep(episode, 'file-0', namePart)?.next).toEqual({
      kind: 'mediaFile',
      mediaFileId: 'file-1',
      name: 'Main Card, Part 3',
    });
    expect(playbackStep(episode, 'file-1', namePart)?.previous).toEqual({
      kind: 'mediaFile',
      mediaFileId: 'file-0',
      name: 'Part 1',
    });
  });

  it('moves to the TV Show Episode beside the Media past its ends, named after its code', () => {
    const episode = episodePlayback({
      files: [[part(1)], [part(2)]],
      // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
      previousEpisode: {id: 'before', group_number: 6, number_in_group: 14},
      nextEpisode: {id: 'after', group_number: 6, number_in_group: 16},
      // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
    });

    expect(playbackStep(episode, 'file-1', namePart)?.next).toEqual({
      kind: 'media',
      mediaId: 'after',
      name: 'S06E16',
    });
    expect(playbackStep(episode, 'file-0', namePart)?.previous).toEqual({
      kind: 'media',
      mediaId: 'before',
      name: 'S06E14',
    });
  });

  it('has no move at the ends of the Library', () => {
    const step = playbackStep(episodePlayback({}), null, namePart);

    expect(step?.next).toBeUndefined();
    expect(step?.previous).toBeUndefined();
  });

  it('names the TV Show Episode and the Part playing', () => {
    const episode = episodePlayback({files: [[part(1)], [part(2)]]});

    expect(playbackStep(episode, 'file-1', namePart)?.subtitle).toBe('S06E15 · Part 2');
  });

  it('names every Part a Media File holds when the Media has several files', () => {
    const movie = moviePlayback([[part(1), part(2)], [part(3)]]);

    expect(playbackStep(movie, 'file-0', namePart)?.subtitle).toBe('Part 1, Part 2');
  });

  it('names no Part when the Media plays from one Media File', () => {
    expect(playbackStep(episodePlayback({}), null, namePart)?.subtitle).toBe('S06E15');
    expect(playbackStep(moviePlayback([[part(1), part(2)]]), null, namePart)?.subtitle).toBeNull();
  });
});
