import {client, type PlaybackSession, type PlayerCast} from '@watchclub/api';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import type {ReadyStream} from '../../src/playback/player';
import {
  type Caster,
  type CastingPlayer,
  type CastSender,
  createCaster,
  type TvLink,
} from '../../src/playback-sessions/casting';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

const STREAM: ReadyStream = {
  url: 'https://watchclub.example.com/api/media-files/file/stream/main.m3u8?token=t',
  mediaFileId: 'file',
  startAt: 0,
  markers: [],
  audioTracks: [],
  textTracks: [],
  tracksReader: {current: null},
  contentId: 'content',
  screenId: 'this-player',
};

/** The casts the API received */
let received: PlayerCast[];

/** Answers a cast. Tests replace it to fail, or to take their time */
let answer: () => Promise<Response>;

/** The User's Playback Session, as the API answers it, or null once it ended */
let session: PlaybackSession | null;
let sessionReadCount: number;

const tv = {
  tvName: 'Living Room',
  sendToken: vi.fn<TvLink['sendToken']>(async () => undefined),
  end: vi.fn<TvLink['end']>(),
};
const connect = vi.fn<CastSender['connect']>();
const player = {
  snapshot: vi.fn<CastingPlayer['snapshot']>(),
  pause: vi.fn<CastingPlayer['pause']>(),
  play: vi.fn<CastingPlayer['play']>(),
};
const onConnecting = vi.fn<(tvName: string | null) => void>();
const onFailed = vi.fn<() => void>();

let caster: Caster;

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  received = [];
  answer = async () => Response.json({token: 'tv-token'});
  session = sessionOn('this-player');
  sessionReadCount = 0;
  vi.stubGlobal('fetch', async (request: Request) => {
    if (request.method === 'GET') {
      sessionReadCount++;
      return Response.json(session);
    }
    const body: PlayerCast = await request.json();
    received.push(body);
    return await answer();
  });
  connect.mockResolvedValue(tv);
  playerShows({isPaused: false});
  caster = createCaster({isAvailable: async () => true, connect}, {onConnecting, onFailed});
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

function sessionOn(screenId: string): PlaybackSession {
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  return {screen_id: screenId, tv: null, player: null};
}

function playerShows({isPaused}: {isPaused: boolean}) {
  player.snapshot.mockReturnValue({
    positionSeconds: 60,
    isPaused,
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    tracks: {audio_track_id: 'audio', text_track_id: null},
    quality: '720p',
  });
}

describe('createCaster', () => {
  it('pauses the Player, and hands what it showed over to the TV', async () => {
    await caster.cast(STREAM, player);

    expect(player.snapshot).toHaveBeenCalledBefore(player.pause);
    expect(onConnecting).toHaveBeenLastCalledWith('Living Room');
    expect(received).toEqual([
      {
        // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
        screen_id: 'this-player',
        media_file_id: 'file',
        tv_name: 'Living Room',
        position_seconds: 60,
        is_paused: false,
        tracks: {audio_track_id: 'audio', text_track_id: null},
        quality: '720p',
        // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
      },
    ]);
    expect(tv.sendToken).toHaveBeenCalledExactlyOnceWith('tv-token');
  });

  it('changes nothing when the User closes the list of TVs', async () => {
    connect.mockResolvedValue(null);

    await caster.cast(STREAM, player);

    expect(player.pause).not.toHaveBeenCalled();
    expect(received).toEqual([]);
    expect(onFailed).not.toHaveBeenCalled();
  });

  it('goes on in the Player when the TV did not take over after 20 seconds', async () => {
    await caster.cast(STREAM, player);

    vi.advanceTimersByTime(19_999);
    expect(tv.end).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    await vi.waitUntil(() => onFailed.mock.calls.length > 0);

    expect(tv.end).toHaveBeenCalledOnce();
    expect(player.play).toHaveBeenCalledOnce();
    expect(onConnecting).toHaveBeenLastCalledWith(null);
    expect(onFailed).toHaveBeenCalledOnce();
  });

  it.each([
    ['the TV took over', sessionOn('the-tv')],
    ['the TV already stopped', null],
  ])(
    'leaves the TV alone after 20 seconds when %s, unheard by a locked phone',
    async (_what, now) => {
      await caster.cast(STREAM, player);

      session = now;
      vi.advanceTimersByTime(20_000);
      await vi.waitUntil(() => sessionReadCount === 1);
      await vi.advanceTimersByTimeAsync(60_000);

      expect(tv.end).not.toHaveBeenCalled();
      expect(player.play).not.toHaveBeenCalled();
      expect(onFailed).not.toHaveBeenCalled();
    },
  );

  it('goes on in the Player after 20 seconds when the API does not answer', async () => {
    await caster.cast(STREAM, player);

    vi.stubGlobal('fetch', () => Promise.reject(new TypeError('Failed to fetch')));
    vi.advanceTimersByTime(20_000);
    await vi.waitUntil(() => onFailed.mock.calls.length > 0);

    expect(tv.end).toHaveBeenCalledOnce();
    expect(player.play).toHaveBeenCalledOnce();
  });

  it('plays on the TV when a phone paused the video as it locked', async () => {
    connect.mockImplementation(async () => {
      playerShows({isPaused: true});
      return tv;
    });

    await caster.cast(STREAM, player);
    expect(received.map(cast => cast.is_paused)).toEqual([false]);

    caster.cancel();
    expect(player.play).toHaveBeenCalledOnce();
  });

  it('leaves the TV alone once it took over, which closes the Player', async () => {
    await caster.cast(STREAM, player);

    caster.dispose();
    vi.advanceTimersByTime(60_000);

    expect(tv.end).not.toHaveBeenCalled();
    expect(onFailed).not.toHaveBeenCalled();
  });

  it.each([
    ['picked a TV', () => Promise.resolve(tv), 1],
    ['closed the list', () => Promise.resolve(null), 0],
    ['got an error', () => Promise.reject(new Error('session_error')), 0],
  ])('does nothing more when the User %s after the Player closed', async (_what, pick, ended) => {
    let pickNow: () => void = () => undefined;
    connect.mockReturnValue(
      new Promise((resolve, reject) => {
        pickNow = () => {
          pick().then(resolve, reject);
        };
      }),
    );

    const casting = caster.cast(STREAM, player);
    caster.dispose();
    pickNow();
    await casting;
    vi.advanceTimersByTime(60_000);

    expect(tv.end).toHaveBeenCalledTimes(ended);
    expect(player.pause).not.toHaveBeenCalled();
    expect(received).toEqual([]);
    expect(onConnecting).not.toHaveBeenCalled();
    expect(onFailed).not.toHaveBeenCalled();
  });

  it("casts after Strict Mode's unmount and mount", async () => {
    caster.dispose();

    await caster.cast(STREAM, player);

    expect(tv.sendToken).toHaveBeenCalledOnce();
  });

  it('goes on in the Player when the User cancels, without an error', async () => {
    await caster.cast(STREAM, player);

    caster.cancel();
    vi.advanceTimersByTime(60_000);

    expect(tv.end).toHaveBeenCalledOnce();
    expect(player.play).toHaveBeenCalledOnce();
    expect(onFailed).not.toHaveBeenCalled();
  });

  it('keeps a Player paused that was, and can cast again', async () => {
    playerShows({isPaused: true});

    await caster.cast(STREAM, player);
    caster.cancel();
    await caster.cast(STREAM, player);

    expect(player.play).not.toHaveBeenCalled();
    expect(received.map(cast => cast.is_paused)).toEqual([true, true]);
  });

  it.each([
    ['answers', async () => Response.json({token: 'late-token'})],
    ['fails', () => Promise.reject(new TypeError('Failed to fetch'))],
  ])('ignores the API when it %s after the User cancelled', async (_what, answerLate) => {
    let answerNow: () => void = () => undefined;
    answer = () =>
      new Promise((resolve, reject) => {
        answerNow = () => {
          answerLate().then(resolve, reject);
        };
      });

    const casting = caster.cast(STREAM, player);
    await vi.waitUntil(() => received.length === 1);
    caster.cancel();
    answerNow();
    await casting;

    expect(tv.sendToken).not.toHaveBeenCalled();
    expect(onFailed).not.toHaveBeenCalled();
  });

  it('goes on in the Player at once when the API refuses', async () => {
    answer = async () =>
      Response.json({code: 'playing_elsewhere', message: 'elsewhere'}, {status: 409});

    await caster.cast(STREAM, player);

    expect(tv.end).toHaveBeenCalledOnce();
    expect(player.play).toHaveBeenCalledOnce();
    expect(onFailed).toHaveBeenCalledOnce();
  });

  it('says when it cannot reach the TV', async () => {
    connect.mockRejectedValue('session_error');

    await caster.cast(STREAM, player);

    expect(player.pause).not.toHaveBeenCalled();
    expect(onFailed).toHaveBeenCalledOnce();
  });
});
