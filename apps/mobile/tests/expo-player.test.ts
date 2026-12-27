import type {PlayerSnapshot, PlayingTracks} from '@watchclub/api';
import type {StreamChoices} from '@watchclub/core/playback/player';
import type {AudioTrack, SubtitleTrack, VideoPlayer} from 'expo-video';
import {beforeEach, describe, expect, it, vi} from 'vitest';
import {createExpoPlayer, type ExpoPlayer} from '@/components/playback/expo-player';

const ENGLISH: AudioTrack = {language: 'en', label: 'anglais', name: 'English', isDefault: true};
const FRENCH: AudioTrack = {language: 'fr', label: 'français', name: 'French', isDefault: false};
const FULL: SubtitleTrack = {language: 'fr', label: 'français', name: 'French', isDefault: true};
const FORCED: SubtitleTrack = {language: 'fr', label: 'français', name: 'French (forced)'};

const STREAM: StreamChoices = {
  mediaFileId: 'file',
  audioTracks: [
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    {id: 'audio-en', name: 'English', forced_text_track: null},
    {
      id: 'audio-fr',
      name: 'French',
      forced_text_track: {id: 'text-forced', name: 'French (forced)'},
    },
  ],
  textTracks: [{id: 'text-fr', name: 'French'}],
  startingTracks: {audio_track_id: 'audio-en', text_track_id: 'text-fr'},
  // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  qualities: [],
};

/** expo-video's player, which does what a test says. */
class FakeVideo {
  // biome-ignore-start lint/style/useReadonlyClassProperties: the tests and the player set them
  status = 'loading';
  playing = false;
  currentTime = 0;
  duration = 1200;
  audioTrack: AudioTrack | null = null;
  subtitleTrack: SubtitleTrack | null = null;
  // biome-ignore-end lint/style/useReadonlyClassProperties: the tests and the player set them
  readonly availableAudioTracks: AudioTrack[] = [ENGLISH, FRENCH];
  readonly availableSubtitleTracks: SubtitleTrack[] = [];
  readonly play = vi.fn<() => void>();
  readonly pause = vi.fn<() => void>();
  private readonly listeners = new Map<string, (event: object) => void>();

  addListener(name: string, listener: (event: object) => void) {
    this.listeners.set(name, listener);
    return {
      remove: () => {
        this.listeners.delete(name);
      },
    };
  }

  emit(name: string, event: object = {}) {
    this.listeners.get(name)?.(event);
  }

  setStatus(status: string) {
    this.status = status;
    this.emit('statusChange', {status});
  }

  setPlaying(isPlaying: boolean) {
    this.playing = isPlaying;
    this.emit('playingChange', {isPlaying});
  }
}

let video: FakeVideo;
let player: ExpoPlayer;
const listener = {
  onReady: vi.fn<() => void>(),
  onTimeUpdate: vi.fn<(seconds: number) => void>(),
  onSeek: vi.fn<(seconds: number) => void>(),
  onPlayingChange: vi.fn<(isPlaying: boolean) => void>(),
  onEnded: vi.fn<() => boolean>(),
  onFailed: vi.fn<() => void>(),
};

beforeEach(() => {
  vi.clearAllMocks();
  video = new FakeVideo();
  player = newPlayer({startsPaused: false});
});

/** Returns the player of a video that starts at 60 seconds. */
function newPlayer({
  startsPaused,
  tracks = STREAM.startingTracks,
}: {
  startsPaused: boolean;
  tracks?: PlayingTracks;
}): ExpoPlayer {
  // biome-ignore lint/nursery/noUnsafeTypeAssertion: it has all that the player uses
  const asVideoPlayer = video as unknown as VideoPlayer;
  return createExpoPlayer(asVideoPlayer, {stream: STREAM, startAt: 60, tracks, startsPaused});
}

/** Loads the video, which then plays from its start. */
function load() {
  player.start(listener);
  video.emit('sourceLoad', {availableSubtitleTracks: [FULL], duration: 1200});
  video.setStatus('readyToPlay');
  video.setPlaying(true);
}

function snapshot(): PlayerSnapshot | undefined {
  return player.shown()?.snapshot;
}

describe('createExpoPlayer', () => {
  // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
  it('plays from where it starts once it is ready, with the default subtitles', () => {
    player.start(listener);
    expect(video.play).not.toHaveBeenCalled();
    expect(player.shown()).toBeNull();

    load();

    expect(video.currentTime).toBe(60);
    expect(video.play).toHaveBeenCalledOnce();
    expect(listener.onReady).toHaveBeenCalledOnce();
    expect(player.shown()).toEqual({
      snapshot: {
        media_file_id: 'file',
        position_seconds: 60,
        is_paused: false,
        // By the names that the server gave them, never by the device's own translation
        tracks: {audio_track_id: 'audio-en', text_track_id: 'text-fr'},
        quality: null,
      },
      audio_tracks: STREAM.audioTracks,
      text_tracks: STREAM.textTracks,
      qualities: [],
    });
  });

  it('catches up with a video that loaded before it listened', () => {
    video.status = 'readyToPlay';
    video.availableSubtitleTracks.push(FULL);

    player.start(listener);

    expect(video.play).toHaveBeenCalledOnce();
    expect(video.subtitleTrack).toBe(FULL);
    expect(player.shown()).not.toBeNull();
  });

  it('waits for the subtitles that the iPhone knows late', () => {
    video.status = 'readyToPlay';
    player.start(listener);
    expect(player.shown()).toBeNull();

    video.emit('sourceLoad', {availableSubtitleTracks: [FULL], duration: 1200});

    expect(snapshot()?.tracks.text_track_id).toBe('text-fr');
  });

  it("is on the audio it starts on when the iPhone doesn't name the only one", () => {
    video.availableAudioTracks.length = 0;
    load();

    expect(snapshot()?.tracks.audio_track_id).toBe('audio-en');
  });

  it('goes on with the tracks that played before an error', () => {
    player = newPlayer({
      startsPaused: false,
      tracks: {audio_track_id: 'audio-fr', text_track_id: null},
    });
    video.availableSubtitleTracks.push(FULL, FORCED);
    load();

    expect(video.audioTrack).toBe(FRENCH);
    // Those of the audio, as subtitles were off
    expect(video.subtitleTrack).toBe(FORCED);
  });

  it('shows the forced subtitles of the audio while subtitles are off, and reads them as off', () => {
    video.availableSubtitleTracks.push(FULL, FORCED);
    load();

    player.pickAudio('audio-fr');
    player.pickSubtitles(null);
    video.emit('subtitleTrackChange', {subtitleTrack: null});

    expect(video.subtitleTrack).toBe(FORCED);
    expect(snapshot()?.tracks.text_track_id).toBeNull();

    player.pickAudio('audio-en');
    video.emit('audioTrackChange', {audioTrack: ENGLISH});
    expect(video.subtitleTrack).toBeNull();
  });

  it("isn't paused while it loads, unless the User paused it", () => {
    load();

    video.setStatus('loading');
    video.setPlaying(false);
    expect(snapshot()?.is_paused).toBe(false);

    player.pause();
    expect(snapshot()?.is_paused).toBe(true);
    video.setStatus('readyToPlay');
    expect(snapshot()?.is_paused).toBe(true);
  });

  it('says that it paused while it is stalled, when the video says nothing', () => {
    load();
    video.setStatus('loading');
    const onChange = vi.fn<() => void>();
    player.onChange(onChange);

    player.pause();

    expect(onChange).toHaveBeenCalledOnce();
    expect(snapshot()?.is_paused).toBe(true);
  });

  it('stays paused when it is asked to before it loads, or starts so', () => {
    player.pause();
    load();
    expect(video.play).not.toHaveBeenCalled();

    video = new FakeVideo();
    player = newPlayer({startsPaused: true});
    load();
    expect(video.play).not.toHaveBeenCalled();
  });

  it('leaves out where the video still is after a jump', () => {
    load();

    player.seek(600);
    video.currentTime = 63;
    video.emit('timeUpdate', {currentTime: 63});
    expect(listener.onSeek).toHaveBeenCalledExactlyOnceWith(600);
    expect(listener.onTimeUpdate).not.toHaveBeenCalled();
    expect(snapshot()?.position_seconds).toBe(600);

    video.currentTime = 601;
    video.emit('timeUpdate', {currentTime: 601});
    expect(listener.onTimeUpdate).toHaveBeenCalledExactlyOnceWith(601);
    expect(snapshot()?.position_seconds).toBe(601);
  });

  it('starts where the User moved it as it loaded, and not before it is ready', () => {
    player.start(listener);

    player.seek(600);
    expect(listener.onSeek).toHaveBeenCalledExactlyOnceWith(600);
    expect(video.currentTime).toBe(0);
    video.emit('sourceLoad', {availableSubtitleTracks: [FULL], duration: 1200});
    video.setStatus('readyToPlay');

    expect(video.currentTime).toBe(600);
    expect(snapshot()?.position_seconds).toBe(600);
  });

  it('stays paused on a video that ended, unless the Player moves on', () => {
    listener.onEnded.mockReturnValueOnce(false);
    load();
    video.emit('playToEnd');
    expect(player.hasEnded()).toBe(false);
    expect(video.pause).not.toHaveBeenCalled();

    listener.onEnded.mockReturnValueOnce(true);
    video.emit('playToEnd');
    expect(player.hasEnded()).toBe(true);
    // Android's player still wants to play, and would after a jump back
    expect(video.pause).toHaveBeenCalledOnce();
    video.setStatus('idle');

    player.seek(1200);
    expect(player.hasEnded()).toBe(true);
    player.seek(600);
    expect(player.hasEnded()).toBe(false);
    expect(snapshot()?.is_paused).toBe(true);
  });

  it('plays a video that ended from its beginning', () => {
    listener.onEnded.mockReturnValueOnce(true);
    load();
    video.emit('playToEnd');
    video.setStatus('idle');
    expect(listener.onEnded).toHaveBeenCalledOnce();
    expect(snapshot()?.is_paused).toBe(true);

    video.play.mockClear();
    player.play();

    expect(video.currentTime).toBe(0);
    expect(video.play).toHaveBeenCalledOnce();
    expect(snapshot()).toMatchObject({position_seconds: 0, is_paused: false});
  });

  it('picks tracks by their IDs, and keeps its own without', () => {
    load();

    player.pickAudio('audio-fr');
    player.pickSubtitles('unknown');
    expect(snapshot()?.tracks).toEqual({
      audio_track_id: 'audio-fr',
      text_track_id: 'text-fr',
    });

    player.pickSubtitles(null);
    expect(snapshot()?.tracks.text_track_id).toBeNull();
  });
  // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case

  it('says that it failed, and then nothing of what it shows', () => {
    load();

    video.setStatus('error');

    expect(listener.onFailed).toHaveBeenCalledOnce();
    expect(player.shown()).toBeNull();
  });
});
