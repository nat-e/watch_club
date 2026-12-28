import type {AudioTrack, SubtitleTrack} from 'expo-video';
import {describe, expect, it} from 'vitest';
import {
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
    const names = playingTrackNames({
      audioTrack: ENGLISH,
      availableAudioTracks: [ENGLISH, FRENCH],
      subtitleTrack: FORCED,
    });

    expect(names).toEqual({audio: 'English - Original', subtitles: 'French (Canada, forced)'});
  });

  it("gives the default audio until the User picks one, which Android doesn't say", () => {
    const names = playingTrackNames({
      audioTrack: null,
      availableAudioTracks: [ENGLISH, FRENCH],
      subtitleTrack: null,
    });

    expect(names).toEqual({audio: 'French (Canada, VFQ)', subtitles: null});
  });

  it('gives no audio while the video loads', () => {
    const loading = {audioTrack: null, availableAudioTracks: [], subtitleTrack: null};

    expect(playingTrackNames(loading)).toEqual({audio: null, subtitles: null});
  });
});

describe('pickableSubtitles', () => {
  it('leaves out the forced ones, which the player lists too', () => {
    expect(pickableSubtitles(AUDIO_TRACKS, [FULL, FORCED])).toEqual([FULL]);
  });
});

describe('subtitlesToSwitchTo', () => {
  const switchTo = (audioTrack: AudioTrack, subtitleTrack: SubtitleTrack | null) =>
    subtitlesToSwitchTo(AUDIO_TRACKS, [FULL, FORCED], {
      audioTrack,
      availableAudioTracks: [ENGLISH, FRENCH],
      subtitleTrack,
    });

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
