import type {Locale, ScreenPlayback, TvReport} from '@watchclub/api';
import type {PlayerManager} from 'chromecast-caf-receiver/cast.framework';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {createTvPlayer, type TvPlayer} from '@/tv/tv-player';

/** The parts of Google's framework that the TV's player uses, with values of their own. */
const FRAMEWORK = {
  // biome-ignore-start lint/style/useNamingConvention: the framework's names
  events: {
    DetailedErrorCode: {LOAD_INTERRUPTED: 904},
    EndedReason: {END_OF_STREAM: 'END_OF_STREAM'},
    ErrorSeverity: {CRITICAL: 2},
    EventType: {
      PLAY: 'PLAY',
      PAUSE: 'PAUSE',
      SEEKED: 'SEEKED',
      MEDIA_FINISHED: 'MEDIA_FINISHED',
      ERROR: 'ERROR',
    },
  },
  messages: {
    PlayerState: {PAUSED: 'PAUSED', PLAYING: 'PLAYING'},
    GenericMediaMetadata: class {},
    Image: class {
      constructor(readonly url: string) {}
    },
    LoadRequestData: class {},
    MediaInformation: class {},
  },
  // biome-ignore-end lint/style/useNamingConvention: the framework's names
};

/** A load that CAF was asked for. */
interface Load {
  request: {
    currentTime: number;
    autoplay: boolean;
    media: {contentUrl: string; metadata: {title: string; subtitle?: string}};
  };
  /** Ends the load, with the video at this second */
  finish: (positionSeconds: number) => Promise<void>;
}

/** CAF's player, which does what a test says. */
function fakeManager() {
  const listeners = new Map<string, (event: object) => void>();
  const audio = {active: 1, getTracks: () => [{trackId: 2}, {trackId: 1}]};
  const text = {active: [3], getTracks: () => [{trackId: 5}, {trackId: 4}, {trackId: 3}]};
  const loads: Load[] = [];
  const manager = {
    loads,
    position: 0,
    state: 'PLAYING',
    seek: vi.fn(),
    play: vi.fn(),
    pause: vi.fn(),
    audio,
    text,
    emit: (type: string, event: object = {}) => {
      listeners.get(type)?.(event);
    },
    addEventListener: (type: string, listener: (event: object) => void) => {
      listeners.set(type, listener);
    },
    removeEventListener: (type: string) => {
      listeners.delete(type);
    },
    getCurrentTimeSec: () => manager.position,
    getPlayerState: () => manager.state,
    getAudioTracksManager: () => ({
      ...audio,
      getActiveId: () => audio.active,
      setActiveById: (id: number) => {
        audio.active = id;
      },
    }),
    getTextTracksManager: () => ({
      ...text,
      setActiveByIds: (ids: number[]) => {
        text.active = ids;
      },
    }),
    load: (request: Load['request']) =>
      new Promise<void>(resolve => {
        loads.push({
          request,
          finish: async positionSeconds => {
            manager.position = positionSeconds;
            manager.state = request.autoplay ? 'PLAYING' : 'PAUSED';
            resolve();
            await vi.advanceTimersByTimeAsync(0);
          },
        });
      }),
  };
  return manager;
}

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
const PLAYBACK: ScreenPlayback = {
  screen_name: 'Living Room',
  content: {id: 'content', content_type: 'tv_show', external_id: '9000004', title: 'Corner Booth'},
  media: [{id: 'media', title: 'The Umbrella', group_number: 6, number_in_group: 15}],
  media_file_id: 'file',
  parts: [{number: 2, name: null}],
  image: null,
  duration_seconds: 1200,
  position_seconds: 60,
  is_paused: false,
  audio_tracks: [
    {
      id: 'audio-1',
      name: 'English',
      forced_text_track: {id: 'forced-1', name: 'English (forced)'},
    },
    {id: 'audio-2', name: 'French', forced_text_track: null},
  ],
  audio_track_id: 'audio-2',
  text_tracks: [
    {id: 'text-1', name: 'English'},
    {id: 'text-2', name: 'French'},
  ],
  text_track_id: null,
  qualities: [],
  quality: null,
};
// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case

let manager: ReturnType<typeof fakeManager>;
let reports: TvReport[];
let player: TvPlayer;

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal('cast', {framework: FRAMEWORK});
  manager = fakeManager();
  reports = [];
  player = createTvPlayer(
    // biome-ignore lint/nursery/noUnsafeTypeAssertion: it has all that the player calls
    manager as unknown as PlayerManager,
    'https://watchclub.example.com',
    report => {
      reports.push(report);
    },
  );
});

afterEach(() => {
  player.dispose();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

/** Has the server say to play this. */
function say(changes: Partial<ScreenPlayback> = {}, locale: Locale = 'fr-FR') {
  player.follow({
    kind: 'state',
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    stream_url: '/api/media-files/file/stream/main.m3u8?token=t&for_tv=true',
    locale,
    playback: {...PLAYBACK, ...changes},
  });
}

/** Returns the last load CAF was asked for. */
function lastLoad(): Load {
  const load = manager.loads.at(-1);
  if (load === undefined) {
    throw new Error('the TV loaded nothing');
  }
  return load;
}

/** Returns a report of the position in the file. */
function positionReport(positionSeconds: number, isPaused = false): TvReport {
  return {
    kind: 'position',
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    media_file_id: 'file',
    position_seconds: positionSeconds,
    is_paused: isPaused,
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  };
}

describe('createTvPlayer', () => {
  it('loads the video from where it starts, with its titles in the Locale', () => {
    say();

    const {currentTime, autoplay, media} = lastLoad().request;
    expect({currentTime, autoplay}).toEqual({currentTime: 60, autoplay: true});
    expect(media.contentUrl).toBe(
      'https://watchclub.example.com/api/media-files/file/stream/main.m3u8?token=t&for_tv=true',
    );
    expect(media.metadata).toMatchObject({title: 'Corner Booth', subtitle: 'S06E15 · Partie 2'});
  });

  it('names a Part in Polish', () => {
    say({}, 'pl-PL');

    expect(lastLoad().request.media.metadata.subtitle).toBe('S06E15 · Część 2');
  });

  it('names a Part in English too, and by its own name', () => {
    player.follow({
      kind: 'state',
      // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
      stream_url: '/main.m3u8',
      locale: 'en-US',
      playback: {
        ...PLAYBACK,
        parts: [
          {number: 1, name: 'Prelims'},
          {number: 2, name: null},
        ],
      },
    });

    expect(lastLoad().request.media.metadata.subtitle).toBe('S06E15 · Prelims, Part 2');
  });

  it("switches to the server's tracks, Off included, without loading again", async () => {
    say();
    await lastLoad().finish(60);
    expect(manager.audio.active).toBe(2);
    expect(manager.text.active).toEqual([]);

    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    say({audio_track_id: 'audio-1', text_track_id: 'text-2'});

    expect(manager.audio.active).toBe(1);
    expect(manager.text.active).toEqual([4]);
    expect(manager.loads).toHaveLength(1);
  });

  it('shows the forced subtitles of the audio while subtitles are off', async () => {
    say();
    await lastLoad().finish(60);
    expect(manager.text.active).toEqual([]);

    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    say({audio_track_id: 'audio-1'});
    // The playlist lists them after those to pick
    expect(manager.text.active).toEqual([5]);

    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    say({audio_track_id: 'audio-1', text_track_id: 'text-1'});
    expect(manager.text.active).toEqual([3]);
    expect(manager.loads).toHaveLength(1);
  });

  it('reports the position every 10 seconds once the video plays', async () => {
    say();
    await vi.advanceTimersByTimeAsync(10_000);
    expect(reports).toEqual([]);

    await lastLoad().finish(60);
    manager.position = 70;
    await vi.advanceTimersByTimeAsync(10_000);

    expect(reports).toEqual([positionReport(60), positionReport(70)]);
  });

  it('moves a video that starts too early, before it reports its position', async () => {
    say();
    await lastLoad().finish(53);
    expect(manager.seek).toHaveBeenCalledExactlyOnceWith(60);
    manager.emit('PLAY');
    expect(reports).toEqual([]);

    manager.position = 60;
    manager.emit('SEEKED');

    expect(reports).toEqual([positionReport(60)]);
  });

  it('plays another Quality from where it is', async () => {
    say();
    await lastLoad().finish(60);
    manager.position = 90;
    manager.state = 'PAUSED';

    say({quality: '720p'});

    const {currentTime, autoplay} = lastLoad().request;
    expect(manager.loads).toHaveLength(2);
    expect({currentTime, autoplay}).toEqual({currentTime: 90, autoplay: false});
  });

  it.each([
    {
      change: 'one replaces another',
      textTracks: [
        {id: 'text-1-sdh', name: 'English (SDH)'},
        {id: 'text-2', name: 'French'},
      ],
      isPaused: true,
    },
    {
      change: 'their order changes',
      textTracks: [
        {id: 'text-2', name: 'French'},
        {id: 'text-1', name: 'English'},
      ],
      isPaused: false,
    },
  ])(
    'loads the Text Tracks again from where it is when $change',
    async ({textTracks, isPaused}) => {
      say();
      await lastLoad().finish(60);
      manager.position = 90;
      manager.state = isPaused ? 'PAUSED' : 'PLAYING';

      // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
      say({text_tracks: textTracks, text_track_id: textTracks[0]?.id ?? null});

      const {currentTime, autoplay} = lastLoad().request;
      expect(manager.loads).toHaveLength(2);
      expect({currentTime, autoplay}).toEqual({currentTime: 90, autoplay: !isPaused});
      await lastLoad().finish(90);
      expect(manager.text.active).toEqual([3]);
    },
  );

  it('ignores a load that another one replaced', async () => {
    say();
    const [replaced] = manager.loads;
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    say({media_file_id: 'next-file', position_seconds: 0});

    await replaced?.finish(0);

    expect(manager.seek).not.toHaveBeenCalled();
    expect(reports).toEqual([]);
  });

  it('says that the video ended until the server says what plays next', async () => {
    say();
    await lastLoad().finish(60);
    reports = [];

    manager.emit('MEDIA_FINISHED', {endedReason: 'INTERRUPTED'});
    expect(reports).toEqual([]);
    manager.emit('MEDIA_FINISHED', {endedReason: 'END_OF_STREAM'});
    await vi.advanceTimersByTimeAsync(10_000);
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    const ended = {kind: 'ended', media_file_id: 'file'};
    expect(reports).toEqual([ended, ended]);

    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    say({media_file_id: 'next-file', position_seconds: 0});
    await vi.advanceTimersByTimeAsync(10_000);
    expect(reports).toHaveLength(2);
  });

  it("reports Google's errors, but not a load that another one interrupted", () => {
    manager.emit('ERROR', {detailedErrorCode: 904, reason: 'LOAD_CANCELLED'});
    manager.emit('ERROR', {
      detailedErrorCode: 905,
      reason: 'LOAD_FAILED',
      severity: 2,
      error: {shakaErrorCode: 1001, data: ['https://watchclub.example.com/?token=t']},
    });

    expect(reports).toEqual([
      // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
      {kind: 'error', code: 905, reason: 'LOAD_FAILED', shaka_code: 1001, is_fatal: true},
    ]);
  });
});
