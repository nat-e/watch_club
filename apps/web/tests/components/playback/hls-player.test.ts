import type {HlsJsAdapter} from '@videojs/react/media/hlsjs-video';
import type {AudioTrackChoice, ShownPlayback, TrackChoice} from '@watchclub/api';
import type {ScreenPlayer} from '@watchclub/core/playback-sessions/screen';
import Hls from 'hls.js';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {createHlsPlayer} from '@/components/playback/hls-player';

const HAVE_METADATA = 1;
const HAVE_CURRENT_DATA = 2;
const HAVE_ENOUGH_DATA = 4;

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
const AUDIO_TRACKS: AudioTrackChoice[] = [
  {id: 'en', name: 'English', forced_text_track: null},
  {id: 'fr', name: 'French', forced_text_track: {id: 'fr-forced', name: 'French (forced)'}},
];
// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case

const TEXT_TRACKS: TrackChoice[] = [
  {id: 'en', name: 'English'},
  {id: 'fr', name: 'French'},
];

/** The hls.js of a video with two Audio Tracks and two Text Tracks, and a track without a playlist. */
class FakeEngine {
  // biome-ignore lint/style/useReadonlyClassProperties: the player sets it
  audioTrack = 0;
  readonly audioTracks = [
    {name: 'English', url: '/audio/en.m3u8?token=t'},
    {name: 'French', url: '/audio/fr.m3u8?token=t'},
  ];
  readonly subtitleTracks = [
    {name: 'Closed captions', url: undefined},
    {name: 'English', url: '/subtitles/en.m3u8?token=t'},
    {name: 'French', url: '/subtitles/fr.m3u8?token=t'},
    {name: 'French (forced)', url: '/subtitles/fr-forced.m3u8?token=t'},
  ];
  readonly levels = [];
  readonly manualLevel = -1;
  private readonly listenersByEvent = new Map<string, Set<() => void>>();

  on(event: string, listener: () => void) {
    const listeners = this.listenersByEvent.get(event) ?? new Set();
    this.listenersByEvent.set(event, listeners.add(listener));
  }

  off(event: string, listener: () => void) {
    this.listenersByEvent.get(event)?.delete(listener);
  }

  emit(event: string) {
    for (const listener of this.listenersByEvent.get(event) ?? []) {
      listener();
    }
  }
}

/** The names of a video's texts, which a browser tells about when one shows. */
class FakeTextTracks extends EventTarget {
  readonly tracks = [
    {kind: 'captions', label: 'Closed captions', mode: 'disabled'},
    {kind: 'subtitles', label: 'English', mode: 'showing'},
    {kind: 'subtitles', label: 'French', mode: 'disabled'},
    {kind: 'subtitles', label: 'French (forced)', mode: 'disabled'},
    // Video.js's own, for the pictures of the seek bar
    {kind: 'metadata', label: 'thumbnails', mode: 'hidden'},
  ];

  [Symbol.iterator]() {
    return this.tracks[Symbol.iterator]();
  }
}

/** A video that plays, whose hls.js comes as it loads. */
class FakeVideo extends EventTarget {
  // biome-ignore-start lint/style/useReadonlyClassProperties: the tests set them
  currentTime = 601;
  readyState = HAVE_ENOUGH_DATA;
  paused = false;
  engine: FakeEngine | null = new FakeEngine();
  // biome-ignore-end lint/style/useReadonlyClassProperties: the tests set them
  readonly textTracks = new FakeTextTracks();

  emit(event: string) {
    this.dispatchEvent(new Event(event));
  }
}

let video: FakeVideo;
let player: ScreenPlayer;
let stopListening: () => void;
const onChange = vi.fn<() => void>();

beforeEach(() => {
  onChange.mockClear();
  vi.stubGlobal('HTMLMediaElement', {
    // biome-ignore-start lint/style/useNamingConvention: the browser's names
    HAVE_METADATA,
    HAVE_CURRENT_DATA,
    HAVE_ENOUGH_DATA,
    // biome-ignore-end lint/style/useNamingConvention: the browser's names
  });
  video = new FakeVideo();
  player = createHlsPlayer(
    // biome-ignore lint/nursery/noUnsafeTypeAssertion: it has all that the player uses
    video as unknown as HlsJsAdapter,
    {mediaFileId: 'file', audioTracks: AUDIO_TRACKS, textTracks: TEXT_TRACKS},
    () => 600,
  );
  stopListening = player.onChange(onChange);
});

afterEach(() => {
  vi.unstubAllGlobals();
});

/** Returns what the player shows once its video plays. */
function shown(): ShownPlayback {
  video.emit('playing');
  const shownNow = player.shown();
  if (shownNow === null) {
    throw new Error("the player can't tell what it shows");
  }
  return shownNow;
}

describe('createHlsPlayer', () => {
  // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
  it('shows the video with the tracks that the server named', () => {
    expect(shown()).toEqual({
      snapshot: {
        media_file_id: 'file',
        position_seconds: 601,
        is_paused: false,
        tracks: {audio_track_id: 'en', text_track_id: 'en'},
        quality: null,
      },
      audio_tracks: AUDIO_TRACKS,
      text_tracks: TEXT_TRACKS,
      qualities: [],
    });
  });

  it("can't tell without hls.js, nor until the browser played the video or refused to", () => {
    // It's about to play by itself, though it says it's paused
    video.paused = true;
    video.readyState = HAVE_METADATA;
    video.emit('timeupdate');
    expect(player.shown()).toBeNull();

    video.readyState = HAVE_ENOUGH_DATA;
    video.emit('canplaythrough');
    expect(player.shown()?.snapshot.is_paused).toBe(true);

    video.engine = null;
    expect(player.shown()).toBeNull();
  });

  it('says where the video starts until it moves there, then where it is, even at 0', () => {
    const position = () => shown().snapshot.position_seconds;
    video.currentTime = 0;
    video.readyState = HAVE_METADATA;
    expect(position()).toBe(600);

    video.readyState = HAVE_CURRENT_DATA;
    expect(position()).toBe(0);
  });

  it('picks tracks by the IDs that the server gives them, and keeps its own without', () => {
    player.pickAudio('fr');
    player.pickSubtitles('fr');
    player.pickAudio('es');
    player.pickSubtitles('es');

    expect(shown().snapshot.tracks).toEqual({audio_track_id: 'fr', text_track_id: 'fr'});
  });
  // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case

  it('turns subtitles off, though a track has no playlist to name it', () => {
    player.pickSubtitles(null);

    expect(video.textTracks.tracks.map(track => track.mode)).toEqual([
      'disabled',
      'disabled',
      'disabled',
      'disabled',
      'hidden',
    ]);
  });

  it('shows the forced subtitles of the audio while subtitles are off, and reads them as off', () => {
    const showing = () => video.textTracks.tracks.find(({mode}) => mode === 'showing')?.label;
    player.pickSubtitles(null);
    player.pickAudio('fr');
    video.engine?.emit(Hls.Events.AUDIO_TRACK_SWITCHING);
    expect(showing()).toBe('French (forced)');
    expect(shown().snapshot.tracks.text_track_id).toBeNull();

    player.pickAudio('en');
    video.engine?.emit(Hls.Events.AUDIO_TRACK_SWITCHING);
    expect(showing()).toBeUndefined();

    player.pickSubtitles('en');
    player.pickAudio('fr');
    video.engine?.emit(Hls.Events.AUDIO_TRACK_SWITCHING);
    expect(showing()).toBe('English');
  });

  it('hears another Audio Track from the hls.js that the video has by then', () => {
    const switchAudio = (engine: FakeEngine | null) => {
      engine?.emit(Hls.Events.AUDIO_TRACK_SWITCHING);
    };
    const first = video.engine;
    switchAudio(first);
    expect(onChange).toHaveBeenCalledTimes(1);

    const second = new FakeEngine();
    video.engine = second;
    video.emit('loadstart');
    switchAudio(first);
    switchAudio(second);
    expect(onChange).toHaveBeenCalledTimes(2);

    // The video lets go of it before the page does
    video.engine = null;
    stopListening();
    switchAudio(second);
    video.emit('pause');
    expect(onChange).toHaveBeenCalledTimes(2);
  });
});
