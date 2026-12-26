import type {AudioTrack, SubtitleTrack} from 'expo-video';
import {describe, expect, it} from 'vitest';
import {playingTrackNames} from '@/components/playback/tracks';

const ENGLISH: AudioTrack = {language: 'en', label: 'anglais', name: 'English', isDefault: false};
const FRENCH: AudioTrack = {language: 'fr', label: 'français', name: 'French', isDefault: true};
const FORCED: SubtitleTrack = {language: 'fr', label: 'français', name: 'French (forced)'};

describe('playingTrackNames', () => {
  it('gives the names of the stream, not those of the device', () => {
    const names = playingTrackNames({
      audioTrack: ENGLISH,
      availableAudioTracks: [ENGLISH, FRENCH],
      subtitleTrack: FORCED,
    });

    expect(names).toEqual({audio: 'English', subtitles: 'French (forced)'});
  });

  it("gives the default audio until the User picks one, which Android doesn't say", () => {
    const names = playingTrackNames({
      audioTrack: null,
      availableAudioTracks: [ENGLISH, FRENCH],
      subtitleTrack: null,
    });

    expect(names).toEqual({audio: 'French', subtitles: null});
  });

  it('gives no audio while the video loads', () => {
    const loading = {audioTrack: null, availableAudioTracks: [], subtitleTrack: null};

    expect(playingTrackNames(loading)).toEqual({audio: null, subtitles: null});
  });
});
