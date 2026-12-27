// @vitest-environment jsdom
import {type QueryClient, QueryClientProvider} from '@tanstack/react-query';
import {
  client,
  type LastPlaying,
  type MediaFileToPlay,
  type NeighboringFile,
  type PlayedOn,
  type PlayingTracks,
} from '@watchclub/api';
import {act, useState} from 'react';
import {createRoot, type Root} from 'react-dom/client';
import {I18nextProvider} from 'react-i18next';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {createI18n} from '../../src/l10n';
import {
  type PlayerPlayback,
  type ReadyStream,
  usePlayerPlayback,
  useStreamPlayback,
} from '../../src/playback/player';
import {createQueryClient} from '../../src/query-client';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
const IN_FRENCH: PlayingTracks = {audio_track_id: 'french-audio', text_track_id: null};

/** Returns the Media File with this ID, as the one before or after the one playing. */
function neighbor(mediaFileId: string): NeighboringFile {
  return {
    media_file_id: mediaFileId,
    media: [{id: mediaFileId, title: null, group_number: 1, number_in_group: 1}],
    parts: [],
  };
}

/** Returns the API's answer to a Player that plays a Media File, between two others. */
function playedOn({screen_id, media_file_id}: MediaFileToPlay): PlayedOn {
  return {
    screen_id,
    playback: {
      media_file_id,
      stream_url: `/api/media-files/${media_file_id}/stream/main.m3u8?token=t`,
      content: {
        id: 'content',
        content_type: 'tv_show',
        external_id: '9000004',
        title: 'Corner Booth',
      },
      media: [],
      parts: [],
      audio_tracks: [],
      text_tracks: [],
      starting_tracks: {audio_track_id: null, text_track_id: null},
      start_seconds: 0,
      markers: [],
      previous: neighbor('previous'),
      next: neighbor('next'),
    },
  };
}
// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case

/** What the Player asked the API to play, in order */
let played: MediaFileToPlay[];
let playback: PlayerPlayback;
/** The tracks that the video plays, or null while it loads */
let playingTracks: PlayingTracks | null;
let queryClient: QueryClient;
let root: Root;

function TestPlayer() {
  const [mediaFileId, setMediaFileId] = useState('first');
  playback = usePlayerPlayback(mediaFileId, {
    openMediaFile: setMediaFileId,
    close: () => undefined,
  });
  return playback.status === 'ready' ? (
    <Stream key={playback.stream.url} stream={playback.stream} />
  ) : null;
}

function Stream({stream}: {stream: ReadyStream}) {
  useStreamPlayback(stream, () => playingTracks);
  return null;
}

/** Waits until the Player shows this Media File, and returns what it can do then. */
async function readyPlayback(mediaFileId: string) {
  await act(() =>
    vi.waitUntil(() => playback.status === 'ready' && playback.stream.mediaFileId === mediaFileId),
  );
  if (playback.status !== 'ready') {
    throw new Error('the Player shows no video');
  }
  return playback;
}

beforeEach(async () => {
  played = [];
  playingTracks = IN_FRENCH;
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('fetch', async (request: Request) => {
    if (request.method === 'PUT') {
      const toPlay: MediaFileToPlay = await request.json();
      played.push(toPlay);
      return Response.json(playedOn(toPlay));
    }
    const screenId = played.at(-1)?.screen_id;
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    return Response.json({screen_id: screenId, tv: null, player: null});
  });

  queryClient = createQueryClient();
  root = createRoot(document.createElement('div'));
  await act(() => {
    root.render(
      <QueryClientProvider client={queryClient}>
        <I18nextProvider i18n={createI18n('en-US')}>
          <TestPlayer />
        </I18nextProvider>
      </QueryClientProvider>,
    );
  });
});

afterEach(async () => {
  await act(() => {
    root.unmount();
  });
  queryClient.clear();
  vi.unstubAllGlobals();
});

describe('usePlayerPlayback', () => {
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  const firstInFrench: LastPlaying = {media_file_id: 'first', tracks: IN_FRENCH};

  it.each<[string, string, (ready: Extract<PlayerPlayback, {status: 'ready'}>) => void]>([
    ['Previous', 'previous', ({previous}) => previous?.play?.()],
    ['Next', 'next', ({next}) => next?.play?.()],
    ['the end of the video', 'next', ({handleMediaFileEnded}) => handleMediaFileEnded()],
    ['the Remote', 'picked', ({openMediaFile}) => openMediaFile('picked')],
  ])('goes on in the tracks that play, moved by %s', async (_, openedMediaFileId, move) => {
    const ready = await readyPlayback('first');

    await act(() => {
      move(ready);
    });
    await readyPlayback(openedMediaFileId);

    expect(played.map(({last_playing: lastPlaying}) => lastPlaying)).toEqual([null, firstInFrench]);
  });

  it('keeps the last tracks when the User moves on before the video loads', async () => {
    const first = await readyPlayback('first');
    await act(() => {
      first.openMediaFile('second');
    });
    const second = await readyPlayback('second');
    playingTracks = null;

    await act(() => {
      second.openMediaFile('third');
    });
    await readyPlayback('third');

    expect(played.at(-1)?.last_playing).toEqual(firstInFrench);
  });
});
