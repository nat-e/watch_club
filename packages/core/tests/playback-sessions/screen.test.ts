import {
  client,
  type PlayerSnapshot,
  type PlayingTracks,
  type ScreenReport,
  type ShownPlayback,
} from '@watchclub/api';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {
  connectScreen,
  type OpenCommand,
  type ScreenLink,
  type ScreenOptions,
  type ScreenPlayer,
} from '../../src/playback-sessions/screen';
import {FakeSocket} from './fake-socket';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case

const PLAYING: ShownPlayback = {
  snapshot: {
    media_file_id: 'file',
    position_seconds: 60,
    is_paused: false,
    tracks: {audio_track_id: 'en', text_track_id: null},
    quality: null,
  },
  audio_tracks: [{id: 'en', name: 'English', forced_text_track: null}],
  text_tracks: [],
  qualities: [],
};

/** A video that a test plays: it moves on with the clock, as the Remote expects. */
function fakePlayer(shown: ShownPlayback | null) {
  const listeners = new Set<() => void>();
  let changedAt = Date.now();
  const player = {
    shown: (): ShownPlayback | null => {
      if (shown === null || shown.snapshot.is_paused) {
        return shown;
      }
      const {snapshot} = shown;
      const position = snapshot.position_seconds + (Date.now() - changedAt) / 1000;
      return {...shown, snapshot: {...snapshot, position_seconds: position}};
    },
    onChange: (listener: () => void) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    play: vi.fn<ScreenPlayer['play']>(),
    pause: vi.fn<ScreenPlayer['pause']>(),
    seek: vi.fn<ScreenPlayer['seek']>(),
    pickAudio: vi.fn<ScreenPlayer['pickAudio']>(),
    pickSubtitles: vi.fn<ScreenPlayer['pickSubtitles']>(),
    pickQuality: vi.fn<ScreenPlayer['pickQuality']>(),
  };
  return {
    ...player,
    listenerCount: () => listeners.size,
    /** Has it show something else, or the same as it plays on. */
    change: (changes: Partial<PlayerSnapshot> | null = {}) => {
      const current = player.shown() ?? PLAYING;
      shown = changes && {...current, snapshot: {...current.snapshot, ...changes}};
      changedAt = Date.now();
      for (const listener of listeners) {
        listener();
      }
    },
  };
}

const onOpen = vi.fn<ScreenOptions['onOpen']>();
const onStop = vi.fn<ScreenOptions['onStop']>();
const onReleased = vi.fn<ScreenOptions['onReleased']>();
let link: ScreenLink;

/** Links a Screen, whose socket opens once it has something to show. */
function connect(options: Partial<ScreenOptions> = {}): ScreenLink {
  link = connectScreen({token: 'a token', onOpen, onStop, onReleased, ...options});
  return link;
}

/** Links a Screen that plays, and returns its video with its open socket. */
function play() {
  const player = fakePlayer(PLAYING);
  connect().control(player);
  const socket = FakeSocket.last();
  socket.open();
  return {player, socket};
}

/** Returns the snapshots that the server received. */
function snapshots(socket: FakeSocket): PlayerSnapshot[] {
  return socket.reports.flatMap((report: ScreenReport) =>
    report.kind === 'shown' ? [report.snapshot] : [],
  );
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  FakeSocket.opened.length = 0;
  vi.stubGlobal('WebSocket', FakeSocket);
});

afterEach(() => {
  link.close();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe('connecting', () => {
  it('waits until the player can tell what it shows, then says it', () => {
    const player = fakePlayer(null);
    connect().control(player);
    player.change(null);
    expect(FakeSocket.opened).toEqual([]);

    player.change({});
    FakeSocket.last().open();

    expect(FakeSocket.last().url).toBe('wss://watchclub.example.com/api/screen?token=a%20token');
    expect(FakeSocket.last().reports).toEqual([{kind: 'shown', ...PLAYING}]);
  });

  it('connects a Chromecast at once, which has nothing to show yet', () => {
    connect({connectsAtOnce: true}).control(fakePlayer(null));

    FakeSocket.last().open();

    expect(FakeSocket.opened).toHaveLength(1);
    expect(FakeSocket.last().reports).toEqual([]);
  });

  it("uses the web app's own address", () => {
    client.setConfig({baseUrl: undefined});
    vi.stubGlobal('window', {location: {origin: 'http://watchclub.localhost:4000'}});

    connect({connectsAtOnce: true});

    expect(FakeSocket.last().url).toBe('ws://watchclub.localhost:4000/api/screen?token=a%20token');
    client.setConfig({baseUrl: 'https://watchclub.example.com'});
  });

  it('connects again to its own Instance once the app signed in to another one', () => {
    play();
    link.disconnect();

    client.setConfig({baseUrl: 'https://other.example.com'});
    link.connect();

    expect(FakeSocket.opened).toHaveLength(2);
    expect(FakeSocket.last().url).toBe('wss://watchclub.example.com/api/screen?token=a%20token');
    client.setConfig({baseUrl: 'https://watchclub.example.com'});
  });

  it('says again what it shows by then, once it connects again', () => {
    const {player, socket} = play();
    player.change({position_seconds: 600});
    socket.drop();

    vi.advanceTimersByTime(1_000);
    FakeSocket.last().open();

    expect(FakeSocket.opened).toHaveLength(2);
    expect(snapshots(FakeSocket.last())).toMatchObject([{position_seconds: 601}]);
  });

  it('ignores a lost socket, which can take a minute to close', () => {
    const {player, socket} = play();
    vi.advanceTimersByTime(31_000);
    expect(FakeSocket.opened).toHaveLength(2);

    socket.say({kind: 'released'});
    socket.say({kind: 'command', command: {kind: 'pause'}});

    expect(onReleased).not.toHaveBeenCalled();
    expect(player.pause).not.toHaveBeenCalled();
  });

  it('leaves while its app is in the background, then comes back', () => {
    const {player, socket} = play();

    link.disconnect();
    player.change({is_paused: true});
    vi.advanceTimersByTime(60_000);
    expect(socket.readyState).toBe(3);
    expect(FakeSocket.opened).toHaveLength(1);

    link.connect();
    FakeSocket.last().open();
    expect(snapshots(FakeSocket.last())).toMatchObject([{is_paused: true}]);
  });
});

describe('reporting', () => {
  it('says nothing as the video plays on', () => {
    const {player, socket} = play();

    for (let second = 0; second < 30; second += 1) {
      vi.advanceTimersByTime(1_000);
      player.change();
    }

    expect(snapshots(socket)).toHaveLength(1);
  });

  it('says when it pauses, changes tracks, seeks or falls behind', () => {
    const {player, socket} = play();
    const tracks: PlayingTracks = {audio_track_id: 'fr', text_track_id: null};

    for (const change of [
      {is_paused: true},
      {is_paused: false},
      {tracks},
      {position_seconds: 600},
      {position_seconds: 597},
    ]) {
      player.change(change);
      vi.advanceTimersByTime(1_000);
    }

    expect(snapshots(socket)).toMatchObject([
      {is_paused: false},
      {is_paused: true},
      {is_paused: false},
      {tracks},
      {position_seconds: 600.3},
      {position_seconds: 597.3},
    ]);
  });

  it('leaves out a pause of an instant, as some players start again after a seek', () => {
    const {player, socket} = play();

    player.change({is_paused: true});
    vi.advanceTimersByTime(100);
    player.change({is_paused: false});
    vi.advanceTimersByTime(1_000);

    expect(snapshots(socket)).toHaveLength(1);
  });

  it('keeps its connection from one Media File to the next', () => {
    const player = fakePlayer(PLAYING);
    const stopControlling = connect().control(player);
    FakeSocket.last().open();

    stopControlling();
    expect(player.listenerCount()).toBe(0);
    expect(link.shown()).toBeNull();
    const next = fakePlayer(null);
    link.control(next);
    vi.advanceTimersByTime(1_000);
    next.change({media_file_id: 'next', position_seconds: 0});
    vi.advanceTimersByTime(1_000);

    expect(FakeSocket.opened).toHaveLength(1);
    expect(snapshots(FakeSocket.last())).toMatchObject([
      {media_file_id: 'file'},
      {media_file_id: 'next'},
    ]);
  });

  it('says that a video failed, and answers the pings', () => {
    const {socket} = play();
    socket.reports.length = 0;

    link.reportFailure('905 LOAD_FAILED', /* isFatal= */ true);
    socket.say({kind: 'ping'});

    expect(socket.reports).toEqual([
      {kind: 'failed', error: '905 LOAD_FAILED', is_fatal: true},
      {kind: 'pong'},
    ]);
  });
});

describe('following', () => {
  it('has the player follow the commands', () => {
    const {player, socket} = play();

    socket.say({kind: 'command', command: {kind: 'play'}});
    socket.say({kind: 'command', command: {kind: 'pause'}});
    socket.say({kind: 'command', command: {kind: 'seek', position_seconds: 0}});
    socket.say({kind: 'command', command: {kind: 'pick_audio', track_id: 'fr'}});
    socket.say({kind: 'command', command: {kind: 'pick_subtitles', track_id: null}});
    socket.say({kind: 'command', command: {kind: 'pick_quality', quality: '720p'}});
    const open: OpenCommand = {
      kind: 'open',
      media_file_id: 'next',
      position_seconds: 0,
      tracks: null,
      quality: null,
      is_paused: false,
    };
    socket.say({kind: 'command', command: open});

    expect(player.play).toHaveBeenCalledOnce();
    expect(player.pause).toHaveBeenCalledOnce();
    expect(player.seek).toHaveBeenCalledExactlyOnceWith(0);
    expect(player.pickAudio).toHaveBeenCalledExactlyOnceWith('fr');
    expect(player.pickSubtitles).toHaveBeenCalledExactlyOnceWith(null);
    expect(player.pickQuality).toHaveBeenCalledExactlyOnceWith('720p');
    expect(onOpen).toHaveBeenCalledExactlyOnceWith(open);
  });

  it.each([
    ['another Screen has the session', {kind: 'released'} as const, onReleased],
    ['the User stopped it', {kind: 'command', command: {kind: 'stop'}} as const, onStop],
  ])('never connects again once %s', (_what, message, listener) => {
    const {player, socket} = play();

    socket.say(message);
    socket.drop();
    player.change({is_paused: true});
    link.connect();
    vi.advanceTimersByTime(120_000);

    expect(listener).toHaveBeenCalledOnce();
    expect(FakeSocket.opened).toHaveLength(1);
    expect(snapshots(socket)).toHaveLength(1);
  });
});
// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
