import {client, type PlayerCast} from '@watchclub/api';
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
  status: 'ready',
  url: 'https://watchclub.example.com/api/media-files/file/stream/main.m3u8?token=t',
  mediaId: 'media',
  mediaFileId: 'file',
  startAt: 0,
  contentId: 'content',
  screenId: 'this-player',
};

/** The casts the API received */
let received: PlayerCast[];

/** Answers a cast. Tests replace it to fail, or to take their time */
let answer: () => Promise<Response>;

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
  vi.stubGlobal('fetch', async (request: Request) => {
    const body: PlayerCast = await request.json();
    received.push(body);
    return await answer();
  });
  connect.mockResolvedValue(tv);
  playerShows({isPaused: false});
  caster = createCaster({isAvailable: async () => true, connect}, STREAM, {onConnecting, onFailed});
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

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
    await caster.cast(player);

    expect(player.snapshot).toHaveBeenCalledBefore(player.pause);
    expect(onConnecting).toHaveBeenLastCalledWith('Living Room');
    expect(received).toEqual([
      {
        // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
        screen_id: 'this-player',
        media_id: 'media',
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

    await caster.cast(player);

    expect(player.pause).not.toHaveBeenCalled();
    expect(received).toEqual([]);
    expect(onFailed).not.toHaveBeenCalled();
  });

  it('goes on in the Player when the TV did not take over after 20 seconds', async () => {
    await caster.cast(player);

    vi.advanceTimersByTime(19_999);
    expect(tv.end).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);

    expect(tv.end).toHaveBeenCalledOnce();
    expect(player.play).toHaveBeenCalledOnce();
    expect(onConnecting).toHaveBeenLastCalledWith(null);
    expect(onFailed).toHaveBeenCalledOnce();
  });

  it('leaves the TV alone once it took over, which closes the Player', async () => {
    await caster.cast(player);

    caster.dispose();
    vi.advanceTimersByTime(60_000);

    expect(tv.end).not.toHaveBeenCalled();
    expect(onFailed).not.toHaveBeenCalled();
  });

  it('goes on in the Player when the User cancels, without an error', async () => {
    await caster.cast(player);

    caster.cancel();
    vi.advanceTimersByTime(60_000);

    expect(tv.end).toHaveBeenCalledOnce();
    expect(player.play).toHaveBeenCalledOnce();
    expect(onFailed).not.toHaveBeenCalled();
  });

  it('keeps a Player paused that was, and can cast again', async () => {
    playerShows({isPaused: true});

    await caster.cast(player);
    caster.cancel();
    await caster.cast(player);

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

    const casting = caster.cast(player);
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

    await caster.cast(player);

    expect(tv.end).toHaveBeenCalledOnce();
    expect(player.play).toHaveBeenCalledOnce();
    expect(onFailed).toHaveBeenCalledOnce();
  });

  it('says when it cannot reach the TV', async () => {
    connect.mockRejectedValue('session_error');

    await caster.cast(player);

    expect(player.pause).not.toHaveBeenCalled();
    expect(onFailed).toHaveBeenCalledOnce();
  });
});
