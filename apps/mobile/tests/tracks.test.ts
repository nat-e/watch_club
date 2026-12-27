import type {AudioTrack, SubtitleTrack} from 'expo-video';
import {describe, expect, it} from 'vitest';
import {
  pickableSubtitles,
  playingTrackNames,
  playingTracksOfLoad,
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

describe('playingTracksOfLoad', () => {
  const stream = {
    audioTracks: AUDIO_TRACKS,
    textTracks: [{id: 'text-fr', name: 'French (Canada)'}],
  };
  const video = {audioTrack: FRENCH, availableAudioTracks: [FRENCH], subtitleTrack: FULL};
  const ids = (audio: string | null, text: string | null) => ({
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    audio_track_id: audio,
    text_track_id: text,
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  });

  it("gives the subtitles, or Off, without the Audio Track that iOS doesn't list", () => {
    const unnamed = {...video, audioTrack: null, availableAudioTracks: []};
    const loaded = {reloadCount: 0, pickedReload: 0};

    expect(playingTracksOfLoad(stream, unnamed, loaded)).toEqual(ids(null, 'text-fr'));
    for (const subtitleTrack of [null, FORCED]) {
      expect(playingTracksOfLoad(stream, {...unnamed, subtitleTrack}, loaded)).toEqual(
        ids(null, null),
      );
    }
  });

  it("can't tell until the present load picked its subtitles", () => {
    const off = {...video, subtitleTrack: null};

    expect(playingTracksOfLoad(stream, off, {reloadCount: 0, pickedReload: null})).toBeNull();
    expect(playingTracksOfLoad(stream, off, {reloadCount: 1, pickedReload: 0})).toBeNull();
    expect(playingTracksOfLoad(stream, video, {reloadCount: 1, pickedReload: 1})).toEqual(
      ids('audio-fr', 'text-fr'),
    );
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
