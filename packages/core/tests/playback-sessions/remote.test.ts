import {MutationObserver, QueryObserver} from '@tanstack/react-query';
import {
  client,
  type PlaybackMedia,
  type PlaybackSession,
  type ScreenPlayback,
} from '@watchclub/api';
import {afterEach, describe, expect, it, vi} from 'vitest';
import {createI18n} from '../../src/l10n';
import {
  playbackSessionQuery,
  remotePlaybackQuery,
} from '../../src/playback-sessions/playback-session';
import {
  playingTitles,
  positionNow,
  qualityChoices,
  remoteCommandMutation,
} from '../../src/playback-sessions/remote';
import {createQueryClient} from '../../src/query-client';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

const t = createI18n('en-US').getFixedT('en-US', 'core');

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
const EPISODE: PlaybackMedia = {
  id: 'media',
  title: 'The Umbrella',
  group_number: 1,
  number_in_group: 3,
};
const MOVIE: PlaybackMedia = {id: 'media', title: null, group_number: null, number_in_group: null};

const PLAYING: ScreenPlayback = {
  screen_name: 'Living Room',
  content: {id: 'content', content_type: 'tv_show', external_id: '9000004', title: 'Corner Booth'},
  media: [EPISODE],
  media_file_id: 'file',
  parts: [],
  image: null,
  duration_seconds: 1200,
  position_seconds: 60,
  is_paused: false,
  audio_tracks: [],
  audio_track_id: null,
  text_tracks: [],
  text_track_id: null,
  qualities: [
    {name: 'original', height: 1080},
    {name: '720p', height: 720},
  ],
  quality: null,
};
const ON_TV: PlaybackSession = {screen_id: 'tv', tv: PLAYING, player: null};
const IN_BROWSER: PlaybackSession = {screen_id: 'laptop', tv: null, player: PLAYING};
// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case

describe('positionNow', () => {
  it('moves on from where the TV was, up to the end', () => {
    expect(positionNow(PLAYING, 10_000, 17_500)).toBe(67.5);
    expect(positionNow(PLAYING, 10_000, 10_000_000)).toBe(1200);
  });

  it('stays there while the TV is paused, and before a clock that ticks late', () => {
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    expect(positionNow({...PLAYING, is_paused: true}, 10_000, 17_500)).toBe(60);
    expect(positionNow(PLAYING, 10_000, 9_500)).toBe(60);
  });
});

describe('remoteCommandMutation', () => {
  /** Moves the Screen from 60 to 600 seconds, which the API answers with this. */
  function seek(answerCommand: () => Promise<Response>, playingOn = ON_TV) {
    vi.stubGlobal('fetch', async (request: Request) =>
      request.method === 'GET' ? Response.json(playingOn) : await answerCommand(),
    );
    const queryClient = createQueryClient();
    queryClient.setQueryData(playbackSessionQuery.queryKey, playingOn, {updatedAt: 0});
    const session = new QueryObserver(queryClient, remotePlaybackQuery);
    session.subscribe(() => undefined);
    const command = new MutationObserver(queryClient, remoteCommandMutation);
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    const sent = command.mutate({body: {kind: 'seek', position_seconds: 600}});
    return {sent, readSession: () => session.getCurrentResult()};
  }

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('shows where the User moves the TV at once, and from when', async () => {
    const {sent, readSession} = seek(async () => new Response(null, {status: 204}));

    expect(readSession().data?.position_seconds).toBe(600);
    expect(readSession().dataUpdatedAt).toBeGreaterThan(0);
    await sent;
    expect(readSession().data?.position_seconds).toBe(600);
  });

  it('shows it for a Player in a browser too', async () => {
    const accept = async () => new Response(null, {status: 204});
    const {sent, readSession} = seek(accept, IN_BROWSER);

    expect(readSession().data?.position_seconds).toBe(600);
    await sent;
  });

  it('shows where the TV is again when the seek fails', async () => {
    const {sent, readSession} = seek(() => Promise.reject(new TypeError('Failed to fetch')));

    await expect(sent).rejects.toThrow();

    await vi.waitFor(() => {
      expect(readSession().data?.position_seconds).toBe(60);
    });
  });
});

describe('playingTitles', () => {
  const numberedPart = (number: number) => `Part ${number}`;

  it('names an Episode by its title, then its TV Show, number and Parts', () => {
    const parts = [{number: 2, name: null}];

    expect(playingTitles('Corner Booth', {media: [EPISODE], parts}, numberedPart)).toEqual({
      title: 'The Umbrella',
      subtitle: 'Corner Booth · S01E03 · Part 2',
      oneLine: 'Corner Booth · S01E03 · Part 2',
    });
  });

  it('names both Episodes of a file of two', () => {
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    const next = {...EPISODE, id: 'next', title: 'The Kettle', number_in_group: 4};

    expect(
      playingTitles('Corner Booth', {media: [EPISODE, next], parts: []}, numberedPart),
    ).toEqual({
      title: 'The Umbrella · The Kettle',
      subtitle: 'Corner Booth · S01E03–E04',
      oneLine: 'Corner Booth · S01E03–E04',
    });
  });

  it('names an Episode without a title by its number', () => {
    const media = [{...EPISODE, title: null}];

    expect(playingTitles('Corner Booth', {media, parts: []}, numberedPart).title).toBe('S01E03');
  });

  it('names another Content on one line, with the Parts that several files hold', () => {
    const parts = [{number: 1, name: 'Main Card'}];

    expect(
      playingTitles('Toro Ávila vs Edgar Lindholm', {media: [MOVIE], parts}, numberedPart),
    ).toEqual({
      title: 'Toro Ávila vs Edgar Lindholm · Main Card',
      subtitle: null,
      oneLine: 'Toro Ávila vs Edgar Lindholm · Main Card',
    });
  });
});

describe('qualityChoices', () => {
  const send = async () => true;

  it('offers Auto, then the Qualities', () => {
    const {options, selectedId} = qualityChoices({...PLAYING, quality: '720p'}, send, t);

    expect(options.map(option => option.label)).toEqual(['Auto', 'Original (1080p)', '720p']);
    expect(selectedId).toBe('720p');
  });

  it('shows the only Quality as the one that plays', () => {
    const original = {name: 'original', height: 480};
    const {options, selectedId} = qualityChoices({...PLAYING, qualities: [original]}, send, t);

    expect(options).toEqual([{id: 'original', label: 'Original (480p)'}]);
    expect(selectedId).toBe('original');
  });
});
