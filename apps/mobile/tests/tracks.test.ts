import type {AudioTrack, SubtitleTrack} from 'expo-video';
import {describe, expect, it} from 'vitest';
import {
  type AvailableTracks,
  pickableSubtitles,
  playingTrackNames,
  subtitlesToSwitchTo,
} from '@/components/playback/tracks';

const ENGLISH: AudioTrack = {
  language: 'en',
  label: 'anglais',
  name: 'English - Original',
  isDefault: false,
};
const FRENCH: AudioTrack = {
  language: 'fr',
  label: 'français',
  name: 'French (Canada, VFQ)',
  isDefault: true,
};
const FORCED: SubtitleTrack = {language: 'fr', label: 'français', name: 'French (Canada, forced)'};
const FULL: SubtitleTrack = {language: 'fr', label: 'français', name: 'French (Canada)'};

const AVAILABLE_TRACKS: AvailableTracks = {audio: [ENGLISH, FRENCH], subtitles: [FULL, FORCED]};

const AUDIO_TRACKS = [
  {
    id: 'audio-fr',
    name: 'French (Canada, VFQ)',
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    forced_text_track: {id: 'text-forced', name: 'French (Canada, forced)'},
  },
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  {id: 'audio-en', name: 'English - Original', forced_text_track: null},
];

describe('playingTrackNames', () => {
  it('gives the names of the stream, not those of the device', () => {
    const names = playingTrackNames({audio: ENGLISH, subtitles: FORCED}, AVAILABLE_TRACKS);

    expect(names).toEqual({audio: 'English - Original', subtitles: 'French (Canada, forced)'});
  });

  it("gives the default audio until the User picks one, which Android doesn't say", () => {
    const names = playingTrackNames({audio: null, subtitles: null}, AVAILABLE_TRACKS);

    expect(names).toEqual({audio: 'French (Canada, VFQ)', subtitles: null});
  });

  it('gives no audio while the video loads', () => {
    const names = playingTrackNames({audio: null, subtitles: null}, {audio: [], subtitles: []});

    expect(names).toEqual({audio: null, subtitles: null});
  });
});

describe('pickableSubtitles', () => {
  it('leaves out the forced ones, which the player lists too', () => {
    expect(pickableSubtitles(AUDIO_TRACKS, [FULL, FORCED])).toEqual([FULL]);
  });
});

describe('subtitlesToSwitchTo', () => {
  const switchTo = (audio: AudioTrack, subtitles: SubtitleTrack | null) =>
    subtitlesToSwitchTo(AUDIO_TRACKS, {audio, subtitles}, AVAILABLE_TRACKS);

  it('shows the forced ones of the audio while subtitles are off', () => {
    expect(switchTo(FRENCH, null)).toEqual(FORCED);
    expect(switchTo(ENGLISH, FORCED)).toBeNull();
  });

  it('changes nothing once they show, nor what the User picked', () => {
    expect(switchTo(FRENCH, FORCED)).toBeUndefined();
    expect(switchTo(ENGLISH, null)).toBeUndefined();
    expect(switchTo(ENGLISH, FULL)).toBeUndefined();
  });
});
