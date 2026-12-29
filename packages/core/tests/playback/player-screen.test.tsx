// @vitest-environment jsdom
import {type QueryClient, QueryClientProvider} from '@tanstack/react-query';
import {
  client,
  type LastPlaying,
  type MediaFileToOpen,
  type MediaFileToPlay,
  type NeighboringFile,
  type Playback,
  type PlaybackSession,
  type PlayingTracks,
  type Screen,
  type ScreenPosition,
  type ShownPlayback,
} from '@watchclub/api';
import {act, StrictMode, useEffect, useState} from 'react';
import {createRoot, type Root} from 'react-dom/client';
import {I18nextProvider} from 'react-i18next';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {createI18n} from '../../src/l10n';
import {
  type PlayerPlayback,
  type ReadyStream,
  type StreamPlayback,
  usePlayerPlayback,
  useStreamPlayback,
} from '../../src/playback/player';
import {playbackSessionQuery} from '../../src/playback-sessions/playback-session';
import {createQueryClient} from '../../src/query-client';
import {FakeSocket} from '../playback-sessions/fake-socket';

const INSTANCE_URL = 'https://watchclub.example.com';
const OTHER_INSTANCE_URL = 'https://other.example.com';

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case

const THIS_PHONE: Screen = {id: 'this-phone', kind: 'phone', name: 'iPhone'};

const IN_FRENCH: PlayingTracks = {audio_track_id: 'french-audio', text_track_id: null};
const STARTING: PlayingTracks = {audio_track_id: 'starting-audio', text_track_id: null};

/** Returns the Media File with this ID, as the one before or after the one playing. */
function neighbor(mediaFileId: string): NeighboringFile {
  return {
    media_file_id: mediaFileId,
    media: [{id: mediaFileId, title: null, group_number: 1, number_in_group: 1}],
    parts: [],
  };
}

/** Returns the API's answer about a Media File, between two others, which its User stopped in. */
function playbackOf(mediaFileId: string): Playback {
  return {
    media_file_id: mediaFileId,
    stream_url: `/api/media-files/${mediaFileId}/stream/main.m3u8?token=t`,
    content: {
      id: 'content',
      content_type: 'tv_show',
      external_id: '9000004',
      title: 'Corner Booth',
    },
    media: [],
    parts: [],
    image: null,
    audio_tracks: [],
    text_tracks: [],
    starting_tracks: STARTING,
    qualities: [],
    locale: 'en-US',
    start_seconds: 1800,
    markers: [],
    previous: neighbor('previous'),
    next: neighbor('next'),
  };
}

/** The requests that the API got from the Player, in order */
let played: MediaFileToPlay[];
let opened: MediaFileToOpen[];
let positions: ScreenPosition[];
/** The URLs of those that it signed with its Screen token, in order */
let signedUrls: string[];
/** Whether another Screen has the Playback Session, as the API sees it */
let isPlayingElsewhere: boolean;
/** Whether the Media Files that the Player moves to are gone from the Library */
let areOthersGone: boolean;
/** The session of the User's connected Screen, as the API answers it */
let session: PlaybackSession | null;

/** The tracks that the video plays, or null while it loads */
let playingTracks: PlayingTracks | null;
let playback: PlayerPlayback;
let streamPlayback: StreamPlayback;
const close = vi.fn<() => void>();
let queryClient: QueryClient;
let root: Root;

function TestPlayer({startAt, takesOver}: {startAt?: number; takesOver?: boolean}) {
  const [mediaFileId, setMediaFileId] = useState('first');
  playback = usePlayerPlayback(mediaFileId, {
    screen: THIS_PHONE,
    startAt,
    takesOver,
    openMediaFile: setMediaFileId,
    close,
  });
  return playback.status === 'ready' ? (
    <Stream key={playback.stream.url} stream={playback.stream} />
  ) : null;
}

function Stream({stream}: {stream: ReadyStream}) {
  streamPlayback = useStreamPlayback(stream);
  const {mediaFileId} = stream;
  const {link} = stream.screen;
  useEffect(
    () =>
      link.control({
        shown: () => playingTracks && shownPlayback(mediaFileId, playingTracks),
        onChange: () => () => undefined,
        play: () => undefined,
        pause: () => undefined,
        seek: () => undefined,
        pickAudio: () => undefined,
        pickSubtitles: () => undefined,
        pickQuality: () => undefined,
      }),
    [link, mediaFileId],
  );
  return null;
}

function shownPlayback(mediaFileId: string, tracks: PlayingTracks): ShownPlayback {
  return {
    snapshot: {
      media_file_id: mediaFileId,
      position_seconds: 60,
      is_paused: false,
      tracks,
      quality: null,
    },
    audio_tracks: [],
    text_tracks: [],
    qualities: [],
  };
}

type ReadyPlayback = Extract<PlayerPlayback, {status: 'ready'}>;

/** Waits until the Player shows this Media File, and returns what it can do then. */
async function readyPlayback(mediaFileId: string): Promise<ReadyPlayback> {
  await act(() =>
    vi.waitUntil(() => playback.status === 'ready' && playback.stream.mediaFileId === mediaFileId),
  );
  if (playback.status !== 'ready') {
    throw new Error('the Player shows no video');
  }
  return playback;
}

async function waitForStatus(status: PlayerPlayback['status']) {
  await act(() => vi.waitUntil(() => playback.status === status));
}

/** Waits for the socket of the Player that plays the first Media File, and takes its connection. */
async function connectedSocket(): Promise<FakeSocket> {
  await readyPlayback('first');
  await act(() => vi.waitUntil(() => FakeSocket.opened.length > 0));
  const socket = FakeSocket.last();
  socket.open();
  return socket;
}

async function answer(request: Request): Promise<Response> {
  const path = new URL(request.url).pathname;
  if (path === '/api/me/playback-session') {
    if (request.method === 'GET') {
      return Response.json(session);
    }
    const toPlay: MediaFileToPlay = await request.json();
    played.push(toPlay);
    return session !== null && !toPlay.take_over
      ? Response.json({kind: 'on_active_screen'})
      : Response.json({
          kind: 'here',
          playback: playbackOf(toPlay.media_file_id),
          screen_token: 'screen-token',
        });
  }

  expect(request.headers.get('Authorization')).toBe('Bearer screen-token');
  signedUrls.push(request.url);
  const body = await request.json();
  if (isPlayingElsewhere) {
    return Response.json({code: 'playing_elsewhere', message: 'elsewhere'}, {status: 409});
  }
  if (path === '/api/screen/media-file') {
    if (areOthersGone) {
      return Response.json({code: 'not_found', message: 'gone'}, {status: 404});
    }
    opened.push(body);
    return Response.json(playbackOf(body.media_file_id));
  }
  positions.push(body);
  return new Response(null, {status: 204});
}

async function openPlayer(player = <TestPlayer />) {
  await act(() => {
    root.render(
      <QueryClientProvider client={queryClient}>
        <I18nextProvider i18n={createI18n('en-US')}>{player}</I18nextProvider>
      </QueryClientProvider>,
    );
  });
}

beforeEach(() => {
  client.setConfig({baseUrl: INSTANCE_URL});
  played = [];
  opened = [];
  positions = [];
  signedUrls = [];
  isPlayingElsewhere = false;
  areOthersGone = false;
  session = null;
  playingTracks = IN_FRENCH;
  close.mockClear();
  FakeSocket.opened.length = 0;
  vi.stubGlobal('WebSocket', FakeSocket);
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('fetch', answer);
  queryClient = createQueryClient();
  root = createRoot(document.createElement('div'));
});

afterEach(async () => {
  await act(() => {
    root.unmount();
  });
  queryClient.clear();
  vi.unstubAllGlobals();
});

describe('playing', () => {
  it('plays here from where the User stopped, and connects with its Screen token', async () => {
    await openPlayer();

    const {stream} = await readyPlayback('first');
    const socket = await connectedSocket();

    expect(played).toEqual([{screen: THIS_PHONE, media_file_id: 'first', take_over: false}]);
    expect(stream.startAt).toBe(1800);
    expect(socket.url).toBe('wss://watchclub.example.com/api/screen?token=screen-token');
    expect(socket.reports).toMatchObject([{kind: 'shown'}]);
  });

  it('stays on the Instance that it asked, when the app signs in to another one meanwhile', async () => {
    vi.stubGlobal('fetch', async (request: Request) => {
      client.setConfig({baseUrl: OTHER_INSTANCE_URL});
      return await answer(request);
    });

    await openPlayer();
    const {stream} = await readyPlayback('first');
    const socket = await connectedSocket();

    expect(stream.url).toBe(`${INSTANCE_URL}/api/media-files/first/stream/main.m3u8?token=t`);
    expect(socket.url).toBe('wss://watchclub.example.com/api/screen?token=screen-token');
  });

  it('starts where it is asked to, in place of the Screen that plays', async () => {
    session = {screen: {id: 'tv', kind: 'tv', name: 'Living Room'}, playing: somethingPlaying()};

    await openPlayer(<TestPlayer startAt={0} takesOver />);

    const {stream} = await readyPlayback('first');
    expect(stream.startAt).toBe(0);
    expect(played).toMatchObject([{take_over: true}]);
  });

  it('opens the Remote on the other Screen that plays it', async () => {
    session = {screen: {id: 'tv', kind: 'tv', name: 'Living Room'}, playing: somethingPlaying()};

    const {queryKey} = playbackSessionQuery;
    queryClient.setQueryData(queryKey, null);

    await openPlayer();
    await waitForStatus('onActiveScreen');

    // The Remote then asks what plays there
    expect(queryClient.getQueryState(queryKey)?.isInvalidated).toBe(true);
    expect(FakeSocket.opened).toEqual([]);
  });

  it('keeps one link once StrictMode ran its effects twice', async () => {
    await openPlayer(
      <StrictMode>
        <TestPlayer />
      </StrictMode>,
    );
    await readyPlayback('first');
    await act(() => vi.waitUntil(() => FakeSocket.opened.length > 0));

    expect(FakeSocket.opened.filter(({readyState}) => readyState !== 3)).toHaveLength(1);
    expect(played).toHaveLength(1);
    expect(opened).toEqual([]);
  });
});

function somethingPlaying(): PlaybackSession['playing'] {
  const {content, media, media_file_id, parts} = playbackOf('first');
  return {
    content,
    media,
    parts,
    image: null,
    qualities: [],
    quality: null,
    media_file_id,
    duration_seconds: 3600,
    position_seconds: 60,
    is_paused: false,
    audio_tracks: [],
    audio_track_id: null,
    text_tracks: [],
    text_track_id: null,
  };
}

describe('moving on', () => {
  const firstInFrench: LastPlaying = {media_file_id: 'first', tracks: IN_FRENCH};

  it.each<[string, string, (ready: ReadyPlayback) => void]>([
    ['Previous', 'previous', ({previous}) => previous?.play?.()],
    ['Next', 'next', ({next}) => next?.play?.()],
    ['the end of the video', 'next', ({handleMediaFileEnded}) => handleMediaFileEnded()],
  ])('goes on in the tracks that play, moved by %s', async (_, openedMediaFileId, move) => {
    await openPlayer();
    const ready = await readyPlayback('first');

    await act(() => {
      move(ready);
    });
    await readyPlayback(openedMediaFileId);

    expect(played).toHaveLength(1);
    expect(opened).toEqual([
      {
        media_file_id: openedMediaFileId,
        start_from: 'beginning',
        last_playing: firstInFrench,
      },
    ]);
  });

  it('stays on its own Instance once the app signed in to another one', async () => {
    await openPlayer();
    const {next} = await readyPlayback('first');

    client.setConfig({baseUrl: OTHER_INSTANCE_URL});
    await act(() => {
      next?.play?.();
    });
    const {stream} = await readyPlayback('next');
    streamPlayback.handleTimeUpdate(60);
    await vi.waitUntil(() => positions.length > 0);

    expect(stream.url).toBe(`${INSTANCE_URL}/api/media-files/next/stream/main.m3u8?token=t`);
    expect(signedUrls).toEqual([
      `${INSTANCE_URL}/api/screen/media-file`,
      `${INSTANCE_URL}/api/screen/position`,
    ]);
  });

  it('goes on in the tracks it would have started on, before its video loads', async () => {
    playingTracks = null;
    await openPlayer();
    const {next} = await readyPlayback('first');

    await act(() => {
      next?.play?.();
    });
    await readyPlayback('next');

    expect(opened[0]?.last_playing).toEqual({media_file_id: 'first', tracks: STARTING});
  });

  it.each([
    ['the beginning, for Up next', 0, 'beginning', 0],
    ['where the User stopped, for a Play on another Screen', null, 'last_position', 1800],
  ])('opens what the server says from %s', async (_what, position, startFrom, startAt) => {
    await openPlayer();
    const socket = await connectedSocket();

    await act(() => {
      socket.say({
        kind: 'command',
        command: {
          kind: 'open',
          media_file_id: 'picked',
          position_seconds: position,
          is_paused: false,
          tracks: null,
          quality: null,
        },
      });
    });
    const {stream} = await readyPlayback('picked');

    expect(opened).toMatchObject([
      {media_file_id: 'picked', start_from: startFrom, last_playing: firstInFrench},
    ]);
    expect(stream.startAt).toBe(startAt);
    expect(FakeSocket.opened).toHaveLength(1);
  });
});

describe('failing to move on', () => {
  it('says why, and leaves the Remote', async () => {
    await openPlayer();
    const socket = await connectedSocket();
    const {next} = await readyPlayback('first');

    areOthersGone = true;
    await act(() => {
      next?.play?.();
    });
    await waitForStatus('failed');

    expect(playback).toEqual({
      status: 'failed',
      message: "We couldn't find this video.",
    });
    expect(socket.readyState).toBe(3);
  });
});

describe('losing the session', () => {
  it('stops once the server says so, and says that it plays somewhere else', async () => {
    await openPlayer();
    const socket = await connectedSocket();

    await act(() => {
      socket.say({kind: 'released'});
    });

    expect(playback.status).toBe('playingElsewhere');
    expect(socket.readyState).toBe(3);
  });

  it('stops at the first position that the API refuses, when its socket is blocked', async () => {
    await openPlayer();
    await readyPlayback('first');

    isPlayingElsewhere = true;
    await act(() => {
      streamPlayback.handleTimeUpdate(1900);
    });

    await waitForStatus('playingElsewhere');
  });

  it('starts nothing at the end of its video, nor takes the session back', async () => {
    await openPlayer();
    const {handleMediaFileEnded} = await readyPlayback('first');

    isPlayingElsewhere = true;
    await act(() => {
      handleMediaFileEnded();
    });

    await waitForStatus('playingElsewhere');
    expect(opened).toEqual([]);
    expect(played).toHaveLength(1);
  });

  it('opens the Remote when it was casting', async () => {
    await openPlayer();
    const socket = await connectedSocket();
    const {stream} = await readyPlayback('first');

    stream.screen.setIsCasting(true);
    await act(() => {
      socket.say({kind: 'released'});
    });

    expect(playback.status).toBe('onActiveScreen');
  });

  it("doesn't open the Remote for a cast of the Media File before", async () => {
    await openPlayer();
    const socket = await connectedSocket();
    const {stream, next} = await readyPlayback('first');

    stream.screen.setIsCasting(true);
    await act(() => {
      next?.play?.();
    });
    await readyPlayback('next');
    await act(() => {
      socket.say({kind: 'released'});
    });

    expect(playback.status).toBe('playingElsewhere');
  });

  it('hears it as it asks, once a phone wakes up from its lock', async () => {
    await openPlayer();
    await readyPlayback('first');
    await expect(streamPlayback.hasSession()).resolves.toBe(true);

    isPlayingElsewhere = true;
    await act(async () => {
      await expect(streamPlayback.hasSession()).resolves.toBe(false);
    });

    expect(playback.status).toBe('playingElsewhere');
  });
});

describe('closing', () => {
  it('closes once the User stops it from the Remote', async () => {
    await openPlayer();
    const socket = await connectedSocket();

    await act(() => {
      socket.say({kind: 'command', command: {kind: 'stop'}});
    });

    expect(close).toHaveBeenCalledOnce();
    expect(socket.readyState).toBe(3);
  });

  it('takes itself off the page under it, whatever an answer on its way says', async () => {
    await openPlayer();
    const socket = await connectedSocket();
    const {queryKey} = playbackSessionQuery;
    const onThisPhone: PlaybackSession = {screen: THIS_PHONE, playing: somethingPlaying()};
    queryClient.setQueryData(queryKey, onThisPhone);

    await act(() => {
      root.render(null);
    });

    expect(queryClient.getQueryData(queryKey)).toBeNull();
    expect(socket.readyState).toBe(3);
  });

  it('leaves the Screen that took over on the Remote', async () => {
    await openPlayer();
    await connectedSocket();
    const onTv: PlaybackSession = {
      screen: {id: 'tv', kind: 'tv', name: 'Living Room'},
      playing: somethingPlaying(),
    };
    queryClient.setQueryData(playbackSessionQuery.queryKey, onTv);

    await act(() => {
      root.render(null);
    });

    expect(queryClient.getQueryData(playbackSessionQuery.queryKey)).toEqual(onTv);
  });

  it('leaves the tab that took over with the same ID on the Remote', async () => {
    await openPlayer();
    const socket = await connectedSocket();
    const {queryKey} = playbackSessionQuery;
    session = {screen: THIS_PHONE, playing: somethingPlaying()};
    queryClient.setQueryData(queryKey, session);

    await act(() => {
      socket.say({kind: 'released'});
    });
    await act(() => {
      root.render(null);
    });

    expect(queryClient.getQueryData(queryKey)).toEqual(session);
  });

  it('saves where it stopped', async () => {
    await openPlayer();
    await readyPlayback('first');
    streamPlayback.handleTimeUpdate(1805);

    await act(() => {
      root.render(null);
    });

    await vi.waitUntil(() => positions.length > 0);
    expect(positions).toEqual([{media_file_id: 'first', position_seconds: 1805}]);
  });
});
// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
