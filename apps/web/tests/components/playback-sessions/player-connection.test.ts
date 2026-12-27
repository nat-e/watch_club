import type {HlsJsAdapter} from '@videojs/react/media/hlsjs-video';
import type {PlayerMessage, PlayerReport} from '@watchclub/api';
import type {PlayerSnapshot} from '@watchclub/core/playback-sessions/casting';
import Hls from 'hls.js';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import type {ControlledPlayer} from '@/components/playback/controlled-player';
import {
  createPlayerConnection,
  onPlayerChange,
  type PlayerConnection,
} from '@/components/playback-sessions/player-connection';

/** The server's end of a socket that the Player opened. */
class FakeSocket {
  static readonly OPEN = 1;
  static opened: FakeSocket[] = [];

  readyState = 0;
  // biome-ignore-start lint/style/useReadonlyClassProperties: the connection sets them
  onopen: (() => void) | null = null;
  onmessage: ((event: {data: string}) => void) | null = null;
  onclose: (() => void) | null = null;
  // biome-ignore-end lint/style/useReadonlyClassProperties: the connection sets them
  readonly reports: PlayerReport[] = [];

  constructor(readonly url: string) {
    FakeSocket.opened.push(this);
  }

  send(report: string) {
    this.reports.push(JSON.parse(report));
  }

  close() {
    this.readyState = 3;
  }

  open() {
    this.readyState = FakeSocket.OPEN;
    this.onopen?.();
  }

  say(message: PlayerMessage) {
    this.onmessage?.({data: JSON.stringify(message)});
  }
}

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
const TRACKS = {audio_track_id: 'en', text_track_id: null};
const PLAYING: PlayerSnapshot = {
  positionSeconds: 60,
  isPaused: false,
  tracks: TRACKS,
  quality: null,
};
/** The report of `PLAYING` */
const SHOWN: PlayerReport = {
  kind: 'shown',
  screen_name: 'Chrome on Mac',
  shown: {
    media_file_id: 'file',
    position_seconds: 60,
    is_paused: false,
    tracks: TRACKS,
    quality: null,
  },
};
// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case

let shown: PlayerSnapshot;
const player = {
  mediaFileId: 'file',
  snapshot: () => shown,
  play: vi.fn<ControlledPlayer['play']>(),
  pause: vi.fn<ControlledPlayer['pause']>(),
  seek: vi.fn<ControlledPlayer['seek']>(),
  pickAudio: vi.fn<ControlledPlayer['pickAudio']>(),
  pickSubtitles: vi.fn<ControlledPlayer['pickSubtitles']>(),
  openMediaFile: vi.fn<ControlledPlayer['openMediaFile']>(),
};
let connection: PlayerConnection;

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  FakeSocket.opened = [];
  vi.stubGlobal('WebSocket', FakeSocket);
  vi.stubGlobal('window', {location: {origin: 'https://watchclub.example.com'}});
  shown = PLAYING;
  connection = createPlayerConnection('this-player', 'Chrome on Mac');
  connection.control(player);
});

afterEach(() => {
  connection.close();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

/** Reports, and returns the socket that opens, which the server takes. */
function openSocket(): FakeSocket {
  connection.report();
  const [socket] = FakeSocket.opened;
  if (socket === undefined) {
    throw new Error('the Player opened no socket');
  }
  socket.open();
  return socket;
}

describe('createPlayerConnection', () => {
  it('connects once the Player can tell its tracks, and says what it shows', () => {
    shown = {...PLAYING, tracks: null};
    connection.report();
    expect(FakeSocket.opened).toEqual([]);

    shown = PLAYING;
    const socket = openSocket();

    expect(socket.url).toBe('wss://watchclub.example.com/api/player?screen_id=this-player');
    expect(socket.reports).toEqual([SHOWN]);
  });

  it('says what the Player shows by then once it connects again', () => {
    openSocket().onclose?.();
    shown = {...PLAYING, tracks: null};
    vi.advanceTimersByTime(1_000);
    const [, whileLoading] = FakeSocket.opened;
    whileLoading?.open();
    expect(whileLoading?.reports).toEqual([]);

    shown = PLAYING;
    connection.report();
    expect(whileLoading?.reports).toEqual([SHOWN]);
    expect(FakeSocket.opened).toHaveLength(2);
  });

  it('has the Player follow the Remote', () => {
    const socket = openSocket();

    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    socket.say({kind: 'command', command: {kind: 'pause'}});
    socket.say({kind: 'command', command: {kind: 'seek', position_seconds: 0}});
    socket.say({kind: 'command', command: {kind: 'pick_audio', track_id: 'fr'}});
    socket.say({kind: 'command', command: {kind: 'pick_subtitles', track_id: null}});
    socket.say({kind: 'command', command: {kind: 'play_media_file', media_file_id: 'next'}});
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case

    expect(player.pause).toHaveBeenCalledOnce();
    expect(player.seek).toHaveBeenCalledExactlyOnceWith(0);
    expect(player.pickAudio).toHaveBeenCalledExactlyOnceWith('fr');
    expect(player.pickSubtitles).toHaveBeenCalledExactlyOnceWith(null);
    expect(player.openMediaFile).toHaveBeenCalledExactlyOnceWith('next');
    expect(player.play).not.toHaveBeenCalled();
  });

  it('never connects again once the server said stop', () => {
    openSocket().say({kind: 'stop'});

    connection.report();
    vi.advanceTimersByTime(120_000);

    expect(FakeSocket.opened).toHaveLength(1);
  });

  it('connects at the next report after it closed, as when StrictMode runs effects twice', () => {
    openSocket();
    connection.close();

    connection.report();

    expect(FakeSocket.opened).toHaveLength(2);
  });
});

/** The hls.js of a video, which only tells its events. */
class FakeEngine {
  private readonly listenersByEvent = new Map<string, Set<() => void>>();

  on(event: string, listener: () => void) {
    const listeners = this.listenersByEvent.get(event) ?? new Set();
    this.listenersByEvent.set(event, listeners.add(listener));
  }

  off(event: string, listener: () => void) {
    this.listenersByEvent.get(event)?.delete(listener);
  }

  switchAudio() {
    for (const listener of this.listenersByEvent.get(Hls.Events.AUDIO_TRACK_SWITCHING) ?? []) {
      listener();
    }
  }
}

/** A video whose hls.js comes as it loads. */
class FakeVideo extends EventTarget {
  engine: FakeEngine | null = null;
  readonly textTracks = new EventTarget();

  load(engine: FakeEngine) {
    this.engine = engine;
    this.dispatchEvent(new Event('loadstart'));
  }
}

describe('onPlayerChange', () => {
  it('hears another Audio Track as soon as the video loads, from the hls.js it has by then', () => {
    const video = new FakeVideo();
    const onChange = vi.fn<() => void>();
    // biome-ignore lint/nursery/noUnsafeTypeAssertion: it has all that the function uses
    const stop = onPlayerChange(video as unknown as HlsJsAdapter, onChange);
    const [first, second] = [new FakeEngine(), new FakeEngine()];

    video.load(first);
    first.switchAudio();
    expect(onChange).toHaveBeenCalledTimes(1);

    video.load(second);
    first.switchAudio();
    second.switchAudio();
    expect(onChange).toHaveBeenCalledTimes(2);

    // The video lets go of it before the page does
    video.engine = null;
    stop();
    second.switchAudio();
    video.dispatchEvent(new Event('pause'));
    expect(onChange).toHaveBeenCalledTimes(2);
  });
});
