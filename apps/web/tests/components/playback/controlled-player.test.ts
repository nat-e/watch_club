import type {HlsJsAdapter} from '@videojs/react/media/hlsjs-video';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {type ControlledPlayer, controlledPlayer} from '@/components/playback/controlled-player';

const HAVE_METADATA = 1;
const HAVE_CURRENT_DATA = 2;

/** A video whose playlists have two Audio Tracks and two Text Tracks, and a track without a playlist. */
function createVideo() {
  return {
    currentTime: 0,
    readyState: HAVE_CURRENT_DATA,
    paused: false,
    engine: {
      audioTrack: 0,
      audioTracks: [
        {name: 'English', url: '/audio/en.m3u8?token=t'},
        {name: 'French', url: '/audio/fr.m3u8?token=t'},
      ],
      subtitleTracks: [
        {name: 'Closed captions', url: undefined},
        {name: 'English', url: '/subtitles/en.m3u8?token=t'},
        {name: 'French', url: '/subtitles/fr.m3u8?token=t'},
      ],
      levels: [],
      manualLevel: -1,
    },
    textTracks: [
      {kind: 'captions', label: 'Closed captions', mode: 'disabled'},
      {kind: 'subtitles', label: 'English', mode: 'showing'},
      {kind: 'subtitles', label: 'French', mode: 'disabled'},
      // Video.js's own, for the pictures of the seek bar
      {kind: 'metadata', label: 'thumbnails', mode: 'hidden'},
    ],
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
