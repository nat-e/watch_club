import type {AudioTrack, SubtitleTrack} from 'expo-video';
import {describe, expect, it} from 'vitest';
import {playingTrackNames, playingTracksOfLoad} from '@/components/playback/tracks';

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

describe('playingTracksOfLoad', () => {
  const stream = {
    audioTracks: [{id: 'audio-fr', name: 'French'}],
    textTracks: [{id: 'text-forced', name: 'French (forced)'}],
  };
  const video = {audioTrack: FRENCH, availableAudioTracks: [FRENCH], subtitleTrack: FORCED};
  const ids = (audio: string | null, text: string | null) => ({
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    audio_track_id: audio,
    text_track_id: text,
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  });

  it("gives the subtitles, or Off, without the Audio Track that iOS doesn't list", () => {
    const unnamed = {...video, audioTrack: null, availableAudioTracks: []};
    const loaded = {reloadCount: 0, pickedReload: 0};

    expect(playingTracksOfLoad(stream, unnamed, loaded)).toEqual(ids(null, 'text-forced'));
    expect(playingTracksOfLoad(stream, {...unnamed, subtitleTrack: null}, loaded)).toEqual(
      ids(null, null),
    );
  });

  it("can't tell until the present load picked its subtitles", () => {
    const off = {...video, subtitleTrack: null};

    expect(playingTracksOfLoad(stream, off, {reloadCount: 0, pickedReload: null})).toBeNull();
    expect(playingTracksOfLoad(stream, off, {reloadCount: 1, pickedReload: 0})).toBeNull();
    expect(playingTracksOfLoad(stream, video, {reloadCount: 1, pickedReload: 1})).toEqual(
      ids('audio-fr', 'text-forced'),
    );
  });
});
