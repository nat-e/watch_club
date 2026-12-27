import type {AudioTrackChoice} from '@watchclub/api';
import {describe, expect, it} from 'vitest';
import {hasForcedSubtitles, subtitlesToShow} from '../../src/playback/forced-subtitles';

const FRENCH_FORCED = {id: 'forced-fr', name: 'French (forced)'};
const ENGLISH_FORCED = {id: 'forced-en', name: 'English (forced)'};

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
const AUDIO_TRACKS: AudioTrackChoice[] = [
  {id: 'audio-fr', name: 'French', forced_text_track: FRENCH_FORCED},
  {id: 'audio-en', name: 'English', forced_text_track: ENGLISH_FORCED},
  {id: 'audio-fr-2', name: 'French (Commentary)', forced_text_track: FRENCH_FORCED},
  {id: 'audio-ja', name: 'Japanese', forced_text_track: null},
];
// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case

describe('hasForcedSubtitles', () => {
  it('tells whether an Audio Track has some', () => {
    expect(hasForcedSubtitles(AUDIO_TRACKS)).toBe(true);
    expect(hasForcedSubtitles(AUDIO_TRACKS.slice(3))).toBe(false);
  });
});

describe('subtitlesToShow', () => {
  it.each([
    {audio: 'French', subtitles: null, wanted: 'French (forced)'},
    // The audio changed
    {audio: 'English', subtitles: 'French (forced)', wanted: 'English (forced)'},
    {audio: 'Japanese', subtitles: 'French (forced)', wanted: null},
    {audio: 'Japanese', subtitles: null, wanted: null},
  ])('follows $audio audio while subtitles are off, from $subtitles', ({wanted, ...shown}) => {
    expect(subtitlesToShow(AUDIO_TRACKS, shown)).toBe(wanted);
  });

  it('keeps the subtitles that the User picked', () => {
    expect(subtitlesToShow(AUDIO_TRACKS, {audio: 'English', subtitles: 'French'})).toBe('French');
  });

  it('keeps what shows while the player cannot name its audio', () => {
    expect(subtitlesToShow(AUDIO_TRACKS, {audio: null, subtitles: 'French (forced)'})).toBe(
      'French (forced)',
    );
    expect(subtitlesToShow(AUDIO_TRACKS, {audio: null, subtitles: null})).toBeNull();
  });
});
