import type {
  Playback,
  PlaybackEpisode,
  PlaybackMediaFile,
  PlaybackPart,
  PlaybackStart,
} from '@watchclub/api';
import {describe, expect, it} from 'vitest';
import {playbackStep} from '../../src/playback/player';

/**
 * Returns what the Player plays for S06E15 of Corner Booth, its Media Files holding the Part numbers
 * given, one file per list.
 */
function episodePlayback(options: {
  files?: PlaybackPart[][];
  start?: PlaybackStart;
  previousEpisode?: PlaybackEpisode;
  nextEpisode?: PlaybackEpisode;
}): Playback {
  return {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    content: {
      id: 'content',
      content_type: 'tv_show',
      external_id: '9000004',
      title: 'Corner Booth',
    },
    media: {id: 'media', title: 'The Umbrella', group_number: 6, number_in_group: 15},
    media_files: mediaFiles(options.files ?? [[part(1)]]),
    start: options.start ?? null,
    previous_episode: options.previousEpisode ?? null,
    next_episode: options.nextEpisode ?? null,
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  };
}

/** Returns what the Player plays for a Movie, its Media Files holding the Parts given. */
function moviePlayback(files: PlaybackPart[][]): Playback {
  return {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    content: {
      id: 'content',
      content_type: 'movie',
      external_id: '9000003',
      title: 'The Paper Comet',
    },
    media: {id: 'media', title: null, group_number: null, number_in_group: null},
    media_files: mediaFiles(files),
    start: null,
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

/** Says "Part 2" as the Player's English does. */
function numberedPart(number: number): string {
  return `Part ${number}`;
}

describe('playbackStep', () => {
  it('returns undefined when the Playback has no Media File', () => {
    expect(playbackStep(moviePlayback([]), null, numberedPart)).toBeUndefined();
  });

  it('plays the picked Media File, else the first', () => {
    const episode = episodePlayback({files: [[part(1)], [part(2)]]});

    expect(playbackStep(episode, 'file-1', numberedPart)?.mediaFile.media_file_id).toBe('file-1');
    expect(playbackStep(episode, null, numberedPart)?.mediaFile.media_file_id).toBe('file-0');
    expect(
      playbackStep(episode, 'another-episodes-file', numberedPart)?.mediaFile.media_file_id,
    ).toBe('file-0');
  });

  it('moves to the Media File beside the one playing, named after its Parts', () => {
    const episode = episodePlayback({files: [[part(1)], [part(2, 'Main Card'), part(3)]]});

    expect(playbackStep(episode, 'file-0', numberedPart)?.next).toEqual({
      kind: 'mediaFile',
      mediaFileId: 'file-1',
      name: 'Main Card, Part 3',
    });
    expect(playbackStep(episode, 'file-1', numberedPart)?.previous).toEqual({
      kind: 'mediaFile',
      mediaFileId: 'file-0',
      name: 'Part 1',
    });
  });

  it('moves to the TV Show Episode beside the Media past its ends, named after its code', () => {
    const episode = episodePlayback({
      files: [[part(1)], [part(2)]],
      // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
      previousEpisode: {id: 'before', group_number: 6, number_in_group: 14, is_in_library: true},
      nextEpisode: {id: 'after', group_number: 6, number_in_group: 16, is_in_library: true},
      // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
    });

    expect(playbackStep(episode, 'file-1', numberedPart)?.next).toEqual({
      kind: 'media',
      mediaId: 'after',
      name: 'S06E16',
    });
    expect(playbackStep(episode, 'file-0', numberedPart)?.previous).toEqual({
      kind: 'media',
      mediaId: 'before',
      name: 'S06E14',
    });
  });

  it('stops before a TV Show Episode that is missing from the Library', () => {
    const episode = episodePlayback({
      // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
      nextEpisode: {id: 'after', group_number: 6, number_in_group: 16, is_in_library: false},
    });

    expect(playbackStep(episode, null, numberedPart)?.next).toEqual({
      kind: 'missingEpisode',
      name: 'S06E16',
    });
  });

  it('starts where the User stopped, until they move to a Media File', () => {
    const episode = episodePlayback({
      files: [[part(1)], [part(2)]],
      // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
      start: {media_file_id: 'file-1', position_seconds: 1800},
    });

    const opened = playbackStep(episode, null, numberedPart);
    expect(opened?.mediaFile.media_file_id).toBe('file-1');
    expect(opened?.startAt).toBe(1800);
    // Back to the file they resumed, after another one
    expect(playbackStep(episode, 'file-1', numberedPart)?.startAt).toBe(0);
  });

  it('has no move at the ends of the Library', () => {
    const step = playbackStep(episodePlayback({}), null, numberedPart);

    expect(step?.next).toBeUndefined();
    expect(step?.previous).toBeUndefined();
  });

  it('names the TV Show Episode and the Part playing', () => {
    const episode = episodePlayback({files: [[part(1)], [part(2)]]});

    expect(playbackStep(episode, 'file-1', numberedPart)?.subtitle).toBe('S06E15 · Part 2');
  });

  it('names every Part a Media File holds when the Media has several files', () => {
    const movie = moviePlayback([[part(1), part(2)], [part(3)]]);

    expect(playbackStep(movie, 'file-0', numberedPart)?.subtitle).toBe('Part 1, Part 2');
  });

  it('names no Part when the Media plays from one Media File', () => {
    expect(playbackStep(episodePlayback({}), null, numberedPart)?.subtitle).toBe('S06E15');
    expect(
      playbackStep(moviePlayback([[part(1), part(2)]]), null, numberedPart)?.subtitle,
    ).toBeNull();
  });
});
