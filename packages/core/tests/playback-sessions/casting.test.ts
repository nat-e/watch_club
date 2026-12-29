import {client, type PlayerCast, type ShownPlayback} from '@watchclub/api';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {
  type Caster,
  type CastingPlayer,
  type CastSender,
  createCaster,
  type TvLink,
} from '../../src/playback-sessions/casting';

const INSTANCE_URL = 'https://watchclub.example.com';
const OTHER_INSTANCE_URL = 'https://other.example.com';

/** The casts the API received */
let received: PlayerCast[];

/** Answers a cast. Tests replace it to fail, or to take their time */
let answer: () => Promise<Response>;

const tv = {
  tvName: 'Living Room',
  sendCredentials: vi.fn<TvLink['sendCredentials']>(async () => undefined),
  end: vi.fn<TvLink['end']>(),
};
const connect = vi.fn<CastSender['connect']>();
const player = {
  shown: vi.fn<CastingPlayer['player']['shown']>(),
  pause: vi.fn<CastingPlayer['player']['pause']>(),
  play: vi.fn<CastingPlayer['player']['play']>(),
};
/** Asks the API whether the Player still has the Playback Session */
const hasSession = vi.fn<CastingPlayer['playback']['hasSession']>();
const setIsCasting = vi.fn<CastingPlayer['stream']['screen']['setIsCasting']>();
const CASTING: CastingPlayer = {
  stream: {
    mediaFileId: 'file',
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    startingTracks: {audio_track_id: 'starting-audio', text_track_id: 'starting-text'},
    screen: {
      id: 'this-player',
      credentials: {instanceUrl: INSTANCE_URL, token: 'token'},
      link: {
        control: () => () => undefined,
        shown: () => null,
        reportFailure: () => undefined,
        disconnect: () => undefined,
        connect: () => undefined,
        close: () => undefined,
      },
      loseSession: () => undefined,
      setIsCasting,
    },
  },
  playback: {position: () => 1800, hasSession},
  player,
};
const onConnecting = vi.fn<(tvName: string | null) => void>();
const onFailed = vi.fn<() => void>();

let caster: Caster;

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  client.setConfig({baseUrl: INSTANCE_URL});
  received = [];
  answer = async () => Response.json({token: 'tv-token'});
  hasSession.mockResolvedValue(true);
  vi.stubGlobal('fetch', async (request: Request) => {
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

function playerShows({isPaused}: {isPaused: boolean}) {
  // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
  const shown: ShownPlayback = {
    snapshot: {
      media_file_id: 'file',
      position_seconds: 60,
      is_paused: isPaused,
      tracks: {audio_track_id: 'audio', text_track_id: null},
      quality: '720p',
    },
    audio_tracks: [],
    text_tracks: [],
    qualities: [],
  };
  // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  player.shown.mockReturnValue(shown);
}

describe('createCaster', () => {
  it('pauses the Player, and hands what it showed over to the TV', async () => {
    await caster.cast(CASTING);

    expect(player.shown).toHaveBeenCalledBefore(player.pause);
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
    expect(tv.sendCredentials).toHaveBeenCalledExactlyOnceWith({
      instanceUrl: INSTANCE_URL,
      token: 'tv-token',
    });
    expect(setIsCasting.mock.calls).toEqual([[true]]);
  });

  it('casts a video that still loads from where it starts, on the tracks it starts on', async () => {
    player.shown.mockReturnValue(null);

    await caster.cast(CASTING);

    expect(received).toMatchObject([
      {
        // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
        media_file_id: 'file',
        position_seconds: 1800,
        is_paused: false,
        tracks: {audio_track_id: 'starting-audio', text_track_id: 'starting-text'},
        // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
        quality: null,
      },
    ]);
  });

  it('changes nothing when the User closes the list of TVs', async () => {
    connect.mockResolvedValue(null);

    await caster.cast(CASTING);

    expect(player.pause).not.toHaveBeenCalled();
    expect(received).toEqual([]);
    expect(onFailed).not.toHaveBeenCalled();
  });

  it('goes on in the Player when the TV did not take over after 20 seconds', async () => {
    await caster.cast(CASTING);

    vi.advanceTimersByTime(19_999);
    expect(tv.end).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    await vi.waitUntil(() => onFailed.mock.calls.length > 0);

    expect(tv.end).toHaveBeenCalledOnce();
    expect(player.play).toHaveBeenCalledOnce();
    expect(onConnecting).toHaveBeenLastCalledWith(null);
    expect(setIsCasting).toHaveBeenLastCalledWith(false);
    expect(onFailed).toHaveBeenCalledOnce();
  });

  it('leaves the TV alone after 20 seconds when it took over, unheard by a locked phone', async () => {
    await caster.cast(CASTING);

    hasSession.mockResolvedValue(false);
    await vi.advanceTimersByTimeAsync(60_000);

    expect(hasSession).toHaveBeenCalledOnce();
    expect(tv.end).not.toHaveBeenCalled();
    expect(player.play).not.toHaveBeenCalled();
    expect(onFailed).not.toHaveBeenCalled();
    expect(setIsCasting).toHaveBeenLastCalledWith(true);
  });

  it('plays on the TV when a phone paused the video as it locked', async () => {
    connect.mockImplementation(async () => {
      playerShows({isPaused: true});
      return tv;
    });

    await caster.cast(CASTING);
    expect(received.map(cast => cast.is_paused)).toEqual([false]);

    caster.cancel();
    expect(player.play).toHaveBeenCalledOnce();
  });

  it('leaves the TV alone once it took over, which closes the Player', async () => {
    await caster.cast(CASTING);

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

    const casting = caster.cast(CASTING);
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

    await caster.cast(CASTING);

    expect(tv.sendCredentials).toHaveBeenCalledOnce();
  });

  it('goes on in the Player when the User cancels, without an error', async () => {
    await caster.cast(CASTING);

    caster.cancel();
    vi.advanceTimersByTime(60_000);

    expect(tv.end).toHaveBeenCalledOnce();
    expect(player.play).toHaveBeenCalledOnce();
    expect(onFailed).not.toHaveBeenCalled();
  });

  it('keeps a Player paused that was, and can cast again', async () => {
    playerShows({isPaused: true});

    await caster.cast(CASTING);
    caster.cancel();
    await caster.cast(CASTING);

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

    const casting = caster.cast(CASTING);
    await vi.waitUntil(() => received.length === 1);
    caster.cancel();
    answerNow();
    await casting;

    expect(tv.sendCredentials).not.toHaveBeenCalled();
    expect(onFailed).not.toHaveBeenCalled();
  });

  it('keeps the token with its Instance when the app signs in to another one meanwhile', async () => {
    answer = async () => {
      client.setConfig({baseUrl: OTHER_INSTANCE_URL});
      return Response.json({token: 'tv-token'});
    };

    await caster.cast(CASTING);

    expect(tv.sendCredentials).toHaveBeenCalledExactlyOnceWith({
      instanceUrl: INSTANCE_URL,
      token: 'tv-token',
    });
  });

  it('asks no Instance once the app signed in to another one, as the User picked a TV', async () => {
    connect.mockImplementation(async () => {
      client.setConfig({baseUrl: OTHER_INSTANCE_URL});
      return tv;
    });

    await caster.cast(CASTING);

    expect(received).toEqual([]);
    expect(tv.sendCredentials).not.toHaveBeenCalled();
    expect(tv.end).toHaveBeenCalledOnce();
    expect(player.play).toHaveBeenCalledOnce();
    expect(onFailed).toHaveBeenCalledOnce();
  });

  it('goes on in the Player at once when the API refuses', async () => {
    answer = async () =>
      Response.json({code: 'playing_elsewhere', message: 'elsewhere'}, {status: 409});

    await caster.cast(CASTING);

    expect(tv.end).toHaveBeenCalledOnce();
    expect(player.play).toHaveBeenCalledOnce();
    expect(onFailed).toHaveBeenCalledOnce();
  });

  it('says when it cannot reach the TV', async () => {
    connect.mockRejectedValue('session_error');

    await caster.cast(CASTING);

    expect(player.pause).not.toHaveBeenCalled();
    expect(onFailed).toHaveBeenCalledOnce();
  });
});
