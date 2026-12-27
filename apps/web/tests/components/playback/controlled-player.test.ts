import type {HlsJsAdapter} from '@videojs/react/media/hlsjs-video';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {
  type ControlledPlayer,
  controlledPlayer,
  keepForcedSubtitles,
} from '@/components/playback/controlled-player';

const HAVE_METADATA = 1;
const HAVE_CURRENT_DATA = 2;

const AUDIO_TRACKS = [
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  {id: 'en', name: 'English', forced_text_track: null},
  {
    id: 'fr',
    name: 'French',
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    forced_text_track: {id: 'fr-forced', name: 'French (forced)'},
  },
];

/** Returns the methods of an `EventTarget` of its own, which `events` sends its events to. */
function eventMethods() {
  const events = new EventTarget();
  return {
    events,
    addEventListener: events.addEventListener.bind(events),
    removeEventListener: events.removeEventListener.bind(events),
  };
}

/**
 * A video whose playlists have two Audio Tracks, two Text Tracks and a forced one, and a track without
 * a playlist.
 */
function createVideo() {
  const {events, addEventListener: on, removeEventListener: off} = eventMethods();
  return {
    ...eventMethods(),
    currentTime: 0,
    readyState: HAVE_CURRENT_DATA,
    paused: false,
    engine: {
      events,
      on,
      off,
      audioTrack: 0,
      audioTracks: [
        {name: 'English', url: '/audio/en.m3u8?token=t'},
        {name: 'French', url: '/audio/fr.m3u8?token=t'},
      ],
      subtitleTracks: [
        {name: 'Closed captions', url: undefined},
        {name: 'English', url: '/subtitles/en.m3u8?token=t'},
        {name: 'French', url: '/subtitles/fr.m3u8?token=t'},
        {name: 'French (forced)', url: '/subtitles/fr-forced.m3u8?token=t'},
      ],
      levels: [],
      manualLevel: -1,
    },
    textTracks: Object.assign(
      [
        {kind: 'captions', label: 'Closed captions', mode: 'disabled'},
        {kind: 'subtitles', label: 'English', mode: 'showing'},
        {kind: 'subtitles', label: 'French', mode: 'disabled'},
        {kind: 'subtitles', label: 'French (forced)', mode: 'disabled'},
        // Video.js's own, for the pictures of the seek bar
        {kind: 'metadata', label: 'thumbnails', mode: 'hidden'},
      ],
      eventMethods(),
    ),
  };
}

let video: ReturnType<typeof createVideo>;
let player: ControlledPlayer;

beforeEach(() => {
  // biome-ignore lint/style/useNamingConvention: the browser's names
  vi.stubGlobal('HTMLMediaElement', {HAVE_METADATA, HAVE_CURRENT_DATA});
  video = createVideo();
  // biome-ignore lint/nursery/noUnsafeTypeAssertion: it has all that the player uses
  player = controlledPlayer(video as unknown as HlsJsAdapter, {
    mediaFileId: 'file',
    audioTracks: AUDIO_TRACKS,
    lastPosition: () => 600,
    openMediaFile: () => undefined,
  });
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('controlledPlayer', () => {
  it('says where the video starts until it moves there, then where it is, even at 0', () => {
    video.readyState = HAVE_METADATA;
    expect(player.snapshot().positionSeconds).toBe(600);

    video.readyState = HAVE_CURRENT_DATA;
    video.currentTime = 601;
    expect(player.snapshot().positionSeconds).toBe(601);

    player.seek(0);
    expect(player.snapshot().positionSeconds).toBe(0);
  });

  it('shows the tracks it picked, by the IDs that the server gives them', () => {
    player.pickAudio('fr');
    player.pickSubtitles('fr');

    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    expect(player.snapshot().tracks).toEqual({audio_track_id: 'fr', text_track_id: 'fr'});
  });

  it('turns subtitles off, though a track has no playlist to name it', () => {
    player.pickSubtitles(null);

    expect(video.textTracks.map(track => track.mode)).toEqual([
      'disabled',
      'disabled',
      'disabled',
      'disabled',
      'hidden',
    ]);
  });

  it('keeps its tracks when it has none with this ID', () => {
    player.pickAudio('es');
    player.pickSubtitles('es');

    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    expect(player.snapshot().tracks).toEqual({audio_track_id: 'en', text_track_id: 'en'});
  });
});

describe('keepForcedSubtitles', () => {
  /** Returns the name of the subtitles that show once the video says that something changed. */
  function shownAfter(change: () => void): string | undefined {
    change();
    video.textTracks.events.dispatchEvent(new Event('change'));
    return video.textTracks.find(track => track.mode === 'showing')?.label;
  }

  it('shows those of the audio while subtitles are off, which stay off for the server', () => {
    // biome-ignore lint/nursery/noUnsafeTypeAssertion: it has all that the function uses
    const stop = keepForcedSubtitles(video as unknown as HlsJsAdapter, AUDIO_TRACKS);

    expect(shownAfter(() => player.pickSubtitles(null))).toBeUndefined();

    player.pickAudio('fr');
    video.engine.events.dispatchEvent(new Event('hlsAudioTrackSwitching'));
    expect(shownAfter(() => undefined)).toBe('French (forced)');
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    expect(player.snapshot().tracks).toEqual({audio_track_id: 'fr', text_track_id: null});

    expect(shownAfter(() => player.pickSubtitles('en'))).toBe('English');
    expect(shownAfter(() => player.pickSubtitles(null))).toBe('French (forced)');

    player.pickAudio('en');
    video.engine.events.dispatchEvent(new Event('hlsAudioTrackSwitching'));
    expect(shownAfter(() => undefined)).toBeUndefined();

    stop();
    player.pickAudio('fr');
    expect(shownAfter(() => undefined)).toBeUndefined();
  });
});
