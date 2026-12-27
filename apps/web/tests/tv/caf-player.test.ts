import {client, type Playback, type PlayerSnapshot} from '@watchclub/api';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {type CafPlayer, createCafPlayer, type Place} from '@/tv/caf-player';
import {FakeManager, FRAMEWORK, playbackOf} from './fake-caf';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case

let manager: FakeManager;
let player: CafPlayer;
const onEnded = vi.fn<(positionSeconds: number) => void>();
const onFailed = vi.fn<(error: string, isFatal: boolean) => void>();
const onChange = vi.fn<() => void>();

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  vi.stubGlobal('cast', {framework: FRAMEWORK});
  manager = new FakeManager();
  player = createCafPlayer(manager.asPlayerManager(), {onEnded, onFailed});
  player.onChange(onChange);
});

afterEach(() => {
  player.dispose();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

/** Loads an Episode a minute in. */
function load(
  changes: Partial<Playback> = {},
  start: Place = {positionSeconds: 60, isPaused: false},
) {
  player.load(playbackOf('file', changes), start);
}

/** Plays the Episode from a minute in, once it loaded. */
async function play() {
  load();
  await manager.lastLoad().finish(60);
}

function snapshot(): PlayerSnapshot | undefined {
  return player.shown()?.snapshot;
}

describe('loading', () => {
  it('loads the video from where it starts, with its titles in the Locale', () => {
    load();

    const {currentTime, autoplay, media} = manager.lastLoad().request;
    expect({currentTime, autoplay}).toEqual({currentTime: 60, autoplay: true});
    expect(media.contentUrl).toBe(
      'https://watchclub.example.com/api/media-files/file/stream/main.m3u8?token=t&for_chromecast=true',
    );
    expect(media.metadata).toMatchObject({title: 'Corner Booth', subtitle: 'S06E15 · Partie 2'});
  });

  it.each([
    ['pl-PL', [{number: 2, name: null}], 'S06E15 · Część 2'],
    [
      'en-US',
      [
        {number: 1, name: 'Prelims'},
        {number: 2, name: null},
      ],
      'S06E15 · Prelims, Part 2',
    ],
  ] as const)('names the Parts in %s', (locale, parts, subtitle) => {
    load({locale, parts: [...parts]});

    expect(manager.lastLoad().request.media.metadata.subtitle).toBe(subtitle);
  });

  it('shows the tracks it starts on, Off included, once it loaded', async () => {
    load();
    expect(player.shown()).toBeNull();

    await manager.lastLoad().finish(60);

    expect(manager.audioTrackId).toBe(2);
    expect(manager.textTrackIds).toEqual([]);
    expect(player.shown()).toEqual({
      snapshot: {
        media_file_id: 'file',
        position_seconds: 60,
        is_paused: false,
        tracks: {audio_track_id: 'audio-2', text_track_id: null},
        quality: null,
      },
      audio_tracks: playbackOf('file').audio_tracks,
      text_tracks: playbackOf('file').text_tracks,
      qualities: playbackOf('file').qualities,
    });
  });

  it('moves a video that starts too early, before it says where it is', async () => {
    load();
    await manager.lastLoad().finish(53);
    expect(manager.seek).toHaveBeenCalledExactlyOnceWith(60);
    manager.emit('TIME_UPDATE');
    expect(player.shown()).toBeNull();

    manager.position = 60;
    manager.emit('SEEKED');

    expect(snapshot()?.position_seconds).toBe(60);
  });

  it('does what the User asks as it loads, once it did', async () => {
    load();
    player.pause();
    player.seek(300);
    player.pickAudio('audio-1');
    player.pickSubtitles('text-2');
    await manager.lastLoad().finish(60);

    expect(manager.pause).toHaveBeenCalledOnce();
    expect(manager.seek).toHaveBeenCalledExactlyOnceWith(300);
    expect(manager.audioTrackId).toBe(1);
    expect(manager.textTrackIds).toEqual([4]);
  });

  it('ignores a load that another one replaced', async () => {
    load();
    const [replaced] = manager.loads;
    player.load(playbackOf('next'), {positionSeconds: 0, isPaused: false});

    await replaced?.finish(60);
    expect(player.shown()).toBeNull();
    await manager.lastLoad().finish(0);

    expect(snapshot()?.media_file_id).toBe('next');
  });
});

describe('playing', () => {
  it('follows what CAF does, but for its loading', async () => {
    await play();

    manager.position = 90;
    manager.state = 'BUFFERING';
    expect(snapshot()).toMatchObject({position_seconds: 90, is_paused: false});

    onChange.mockClear();
    manager.state = 'PAUSED';
    manager.emit('PAUSE');
    expect(onChange).toHaveBeenCalledOnce();
    expect(snapshot()?.is_paused).toBe(true);
  });

  it('switches its tracks without loading again, and keeps them when it lacks one', async () => {
    await play();

    player.pickAudio('audio-1');
    player.pickSubtitles('text-2');
    player.pickAudio('unknown');
    player.pickSubtitles('unknown');
    expect(snapshot()?.tracks).toEqual({audio_track_id: 'audio-1', text_track_id: 'text-2'});

    player.pickSubtitles(null);
    expect(manager.textTrackIds).toEqual([]);
    expect(manager.loads).toHaveLength(1);
  });

  it('plays another Quality from where it is, with its tracks', async () => {
    await play();
    player.pickSubtitles('text-1');
    manager.position = 90;
    manager.state = 'PAUSED';

    player.pickQuality('720p');

    const {currentTime, autoplay, media} = manager.lastLoad().request;
    expect({currentTime, autoplay}).toEqual({currentTime: 90, autoplay: false});
    expect(media.contentUrl).toContain('&quality=720p');
    manager.textTrackIds = [];
    await manager.lastLoad().finish(90);
    expect(snapshot()).toMatchObject({
      quality: '720p',
      tracks: {audio_track_id: 'audio-2', text_track_id: 'text-1'},
    });

    // The one it plays, and one it doesn't have
    player.pickQuality('720p');
    player.pickQuality('480p');
    expect(manager.loads).toHaveLength(2);
    player.pickQuality(null);
    expect(manager.lastLoad().request.media.contentUrl).not.toContain('quality=');
  });

  it('keeps the Quality picked for the videos that have it, and plays the others in Auto', async () => {
    // Before any video, as a cast does
    player.pickQuality('720p');
    await play();
    expect(snapshot()?.quality).toBe('720p');

    load({qualities: []});
    await manager.lastLoad().finish(60);
    expect(snapshot()?.quality).toBeNull();

    await play();
    expect(snapshot()?.quality).toBe('720p');
    expect(manager.loads).toHaveLength(3);
  });

  it('says that the video ended, but not when another one replaces it', async () => {
    await play();

    manager.emit('MEDIA_FINISHED', {endedReason: 'INTERRUPTED', currentMediaTime: 90});
    expect(onEnded).not.toHaveBeenCalled();
    manager.emit('MEDIA_FINISHED', {endedReason: 'END_OF_STREAM', currentMediaTime: 1200});

    expect(onEnded).toHaveBeenCalledExactlyOnceWith(1200);
    expect(player.shown()).toBeNull();
  });
});

describe('failing', () => {
  it('says so with its codes, never with a URL, and plays again when asked', async () => {
    await play();
    manager.position = 90;

    manager.emit('ERROR', {detailedErrorCode: 904, reason: 'LOAD_CANCELLED'});
    expect(onFailed).not.toHaveBeenCalled();
    manager.emit('ERROR', {
      detailedErrorCode: 905,
      reason: 'LOAD_FAILED',
      severity: 2,
      error: {shakaErrorCode: 1001, data: ['https://watchclub.example.com/?token=t']},
    });

    expect(onFailed).toHaveBeenCalledExactlyOnceWith('905 LOAD_FAILED 1001', true);
    expect(snapshot()).toMatchObject({position_seconds: 90, is_paused: true});

    player.play();
    const {currentTime, autoplay} = manager.lastLoad().request;
    expect({currentTime, autoplay}).toEqual({currentTime: 90, autoplay: true});
  });

  it('goes on after an error that it recovers from', async () => {
    await play();

    manager.emit('ERROR', {detailedErrorCode: 321, severity: 1});

    expect(onFailed).toHaveBeenCalledExactlyOnceWith('321', false);
    expect(snapshot()?.is_paused).toBe(false);
  });
});
// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
