import type {MediaFileToOpen, Playback, ScreenPosition} from '@watchclub/api';
import type {CastReceiverContext} from 'chromecast-caf-receiver/cast.framework';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {start, stop} from '@/tv/tv';
import {FakeSocket} from '../../../../packages/core/tests/playback-sessions/fake-socket';
import {FakeManager, FRAMEWORK, playbackOf} from './fake-caf';

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case

let manager: FakeManager;
const close = vi.fn<() => void>();

/** What the TV asked the API, in order */
let opened: MediaFileToOpen[];
let positions: ScreenPosition[];
let requests: Request[];

/** Answers a Media File to open. Tests replace it to fail */
let answerOpen: (mediaFileId: string) => Response;

/** What the API says of each Media File */
const PLAYBACKS: Record<string, Partial<Playback>> = {
  first: {next: {media_file_id: 'second', media: [], parts: []}},
  // The next Episode is missing from the Library
  second: {qualities: [], next: {media_file_id: null, media: [], parts: []}},
};

beforeEach(() => {
  vi.useFakeTimers();
  close.mockClear();
  opened = [];
  positions = [];
  requests = [];
  answerOpen = mediaFileId => Response.json(playbackOf(mediaFileId, PLAYBACKS[mediaFileId]));
  FakeSocket.opened.length = 0;
  vi.stubGlobal('WebSocket', FakeSocket);
  vi.stubGlobal('cast', {framework: FRAMEWORK});
  vi.stubGlobal('fetch', async (request: Request) => {
    requests.push(request);
    const body = await request.json();
    if (request.url.endsWith('/api/screen/media-file')) {
      opened.push(body);
      return answerOpen(body.media_file_id);
    }
    positions.push(body);
    return new Response(null, {status: 204});
  });

  manager = new FakeManager();
  const context = {getPlayerManager: () => manager.asPlayerManager(), stop: close};
  // biome-ignore lint/nursery/noUnsafeTypeAssertion: it has all that the TV's code calls
  start(context as unknown as CastReceiverContext, {
    origin: 'https://watchclub.example.com',
    token: 'screen-token',
  });
  FakeSocket.last().open();
});

afterEach(() => {
  stop();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

/** Has the server tell the TV to go on with what was cast, a minute into the first Episode in 720p. */
function cast() {
  FakeSocket.last().say({
    kind: 'command',
    command: {
      kind: 'open',
      media_file_id: 'first',
      position_seconds: 60,
      tracks: {audio_track_id: 'audio-1', text_track_id: 'text-1'},
      quality: '720p',
      is_paused: false,
    },
  });
}

/** Casts, and waits until the first Episode plays. */
async function castAndPlay() {
  cast();
  await settle();
  await manager.lastLoad().finish(60);
}

/** Lets the requests on their way end. */
async function settle() {
  await vi.advanceTimersByTimeAsync(0);
}

async function endVideo() {
  manager.emit('MEDIA_FINISHED', {endedReason: 'END_OF_STREAM', currentMediaTime: 1200});
  await settle();
}

describe('the TV', () => {
  it('goes on with what was cast, and says what it shows', async () => {
    await castAndPlay();
    await vi.advanceTimersByTimeAsync(1_000);

    expect(FakeSocket.last().url).toBe('wss://watchclub.example.com/api/screen?token=screen-token');
    expect(opened).toEqual([
      {
        media_file_id: 'first',
        start_from: 'beginning',
        // The same Media File: the server then keeps the very same tracks
        last_playing: {
          media_file_id: 'first',
          tracks: {audio_track_id: 'audio-1', text_track_id: 'text-1'},
        },
        quality: '720p',
      },
    ]);
    expect(manager.lastLoad().request.currentTime).toBe(60);
    expect(FakeSocket.last().reports).toMatchObject([
      {kind: 'shown', snapshot: {media_file_id: 'first', quality: '720p'}},
    ]);
  });

  it('saves its position as it plays, signed with its token, without keepalive', async () => {
    await castAndPlay();

    manager.position = 70;
    manager.emit('TIME_UPDATE');
    await settle();

    expect(positions).toEqual([{media_file_id: 'first', position_seconds: 70}]);
    const request = requests[requests.length - 1];
    expect(request?.url).toBe('https://watchclub.example.com/api/screen/position');
    expect(request?.headers.get('Authorization')).toBe('Bearer screen-token');
    // Chrome before version 81 refuses it for another origin
    expect(request?.keepalive).toBe(false);
  });

  it('saves its position as it pauses', async () => {
    await castAndPlay();

    manager.position = 65;
    manager.state = 'PAUSED';
    manager.emit('PAUSE');
    await settle();

    expect(positions).toEqual([{media_file_id: 'first', position_seconds: 65}]);
  });

  it('plays what follows, in its languages, then closes when nothing does', async () => {
    await castAndPlay();

    await endVideo();

    expect(positions).toEqual([{media_file_id: 'first', position_seconds: 1200}]);
    expect(opened[1]).toEqual({
      media_file_id: 'second',
      start_from: 'beginning',
      last_playing: {
        media_file_id: 'first',
        tracks: {audio_track_id: 'audio-2', text_track_id: null},
      },
      quality: '720p',
    });
    await manager.lastLoad().finish(1800);
    expect(close).not.toHaveBeenCalled();
    await endVideo();

    expect(positions[positions.length - 1]).toMatchObject({media_file_id: 'second'});
    expect(close).toHaveBeenCalledOnce();
  });

  it('keeps the Quality picked for the Media Files that have it', async () => {
    await castAndPlay();
    const pick = {kind: 'pick_quality', quality: '1080p'} as const;
    FakeSocket.last().say({kind: 'command', command: pick});
    await manager.lastLoad().finish(60);

    await endVideo();
    expect(opened[1]?.quality).toBe('1080p');
    await manager.lastLoad().finish(0);
    const upNext = {
      kind: 'open',
      media_file_id: 'first',
      position_seconds: 0,
      tracks: null,
      quality: null,
      is_paused: false,
    } as const;
    FakeSocket.last().say({kind: 'command', command: upNext});
    await settle();

    // The second one doesn't have it
    expect(opened[2]?.quality).toBe('1080p');
    expect(manager.lastLoad().request.media.contentUrl).toContain('quality=1080p');
  });

  it('asks again until the server answers, unless the User picks something else', async () => {
    const answers = answerOpen;
    answerOpen = () => new Response(null, {status: 502});
    cast();
    await vi.advanceTimersByTimeAsync(12_000);
    expect(opened).toHaveLength(3);

    answerOpen = answers;
    await vi.advanceTimersByTimeAsync(5_000);

    expect(opened).toHaveLength(4);
    expect(manager.loads).toHaveLength(1);
  });

  it.each([
    ['another Screen has the session', 409, 'playing_elsewhere'],
    ['its device signed out', 401, 'unauthorized'],
    ['the file is gone', 404, 'not_found'],
  ])('closes when %s', async (_what, status, code) => {
    answerOpen = () => Response.json({code, message: 'refused'}, {status});

    cast();
    await settle();

    expect(close).toHaveBeenCalledOnce();
    expect(manager.loads).toEqual([]);
  });

  it.each([
    ['the User stops it', {kind: 'command', command: {kind: 'stop'}} as const],
    ['another Screen takes over', {kind: 'released'} as const],
  ])('saves where it stopped, then closes, once %s', async (_what, message) => {
    await castAndPlay();
    manager.position = 65;
    manager.emit('TIME_UPDATE');

    FakeSocket.last().say(message);
    await settle();

    expect(positions).toEqual([{media_file_id: 'first', position_seconds: 65}]);
    expect(close).toHaveBeenCalledOnce();
    expect(FakeSocket.last().readyState).toBe(3);
  });

  it('closes even when the server never answers its last position', async () => {
    await castAndPlay();
    manager.position = 65;
    manager.emit('TIME_UPDATE');
    vi.stubGlobal('fetch', () => new Promise(() => undefined));

    FakeSocket.last().say({kind: 'released'});
    await settle();
    expect(close).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(2_000);

    expect(close).toHaveBeenCalledOnce();
  });

  it('reports what fails, for the server to log', async () => {
    await castAndPlay();

    manager.emit('ERROR', {detailedErrorCode: 905, reason: 'LOAD_FAILED', severity: 2});

    const {reports} = FakeSocket.last();
    expect(reports[reports.length - 1]).toEqual({
      kind: 'failed',
      error: '905 LOAD_FAILED',
      is_fatal: true,
    });
  });

  it('leaves without closing the page when another cast starts on it', async () => {
    await castAndPlay();

    stop();

    expect(FakeSocket.last().readyState).toBe(3);
    expect(close).not.toHaveBeenCalled();
  });
});
// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
