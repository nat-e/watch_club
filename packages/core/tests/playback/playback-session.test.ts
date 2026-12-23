// @vitest-environment happy-dom
import {focusManager, QueryClientProvider} from '@tanstack/react-query';
import {cleanup, renderHook, waitFor} from '@testing-library/react';
import {client, type MediaToPlay, type Playback, type PlaybackSession} from '@watchclub/api';
import {createElement, type ReactNode} from 'react';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {
  type PlayedMedia,
  queryKeysShowingPlaybackSession,
  usePlayMedia,
} from '../../src/playback/playback-session';
import {createQueryClient} from '../../src/query-client';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

/** The API's Playback Session of the User */
let session: PlaybackSession | null;

/** What the Player under test asked to play, in order */
let plays: MediaToPlay[];

/** The number of times the Player read the session */
let sessionReadCount: number;

/** Answers a play. Tests replace it to fail, or to take their time */
let answerPlay: (mediaId: string) => Promise<Response>;

let queryClient: ReturnType<typeof createQueryClient>;

beforeEach(() => {
  session = null;
  plays = [];
  sessionReadCount = 0;
  answerPlay = async mediaId => Response.json({screen: 'player', playback: playbackOf(mediaId)});
  queryClient = createQueryClient();
  vi.stubGlobal('fetch', async (request: Request) => {
    if (request.method === 'GET') {
      sessionReadCount += 1;
      return Response.json(session);
    }
    const body: MediaToPlay = await request.json();
    plays.push(body);
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    session = {screen_id: body.screen_id};
    return await answerPlay(body.media_id);
  });
});

afterEach(() => {
  cleanup();
  queryClient.clear();
  vi.unstubAllGlobals();
});

/** Returns what a Player plays for the Media. */
function playbackOf(mediaId: string): Playback {
  return {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    content: {id: 'content', content_type: 'tv_show', external_id: '1668', title: 'Friends'},
    media: {id: mediaId, title: 'The One', group_number: 6, number_in_group: 15},
    media_files: [],
    start: null,
    previous_episode: null,
    next_episode: null,
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  };
}

/** Opens the Player on the Media, as the apps do in development, where React runs effects twice. */
function openPlayer(mediaId: string) {
  const wrapper = ({children}: {children: ReactNode}) =>
    createElement(QueryClientProvider, {client: queryClient}, children);
  return renderHook((id: string) => usePlayMedia(id), {
    initialProps: mediaId,
    wrapper,
    reactStrictMode: true,
  });
}

/** Moves the session to another Player of the User, without telling this one. */
function playElsewhere(): void {
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  session = {screen_id: 'another-player'};
}

/** Reloads what shows the session, as its change over the changes stream does. */
async function hearOfTheSession(): Promise<void> {
  for (const queryKey of queryKeysShowingPlaybackSession()) {
    await queryClient.invalidateQueries({queryKey});
  }
}

/** Waits until the Player plays the Media, and has read the session since. */
async function waitUntilPlaying(player: {current: PlayedMedia}, mediaId: string): Promise<void> {
  await waitFor(() => {
    expect(player.current).toMatchObject({status: 'playing', playback: {media: {id: mediaId}}});
    expect(queryClient.isFetching()).toBe(0);
  });
}

describe('usePlayMedia', () => {
  it('plays a Media when it opens, and never again by itself', async () => {
    const {result} = openPlayer('first');
    await waitUntilPlaying(result, 'first');
    const playCount = plays.length;
    const readCount = sessionReadCount;

    // The changes stream opens again, and the User comes back to the window
    await queryClient.invalidateQueries();
    focusManager.setFocused(false);
    focusManager.setFocused(true);
    focusManager.setFocused(undefined);
    await waitUntilPlaying(result, 'first');

    expect(sessionReadCount).toBeGreaterThan(readCount);
    expect(plays).toHaveLength(playCount);
    expect(new Set(plays.map(play => play.media_id))).toEqual(new Set(['first']));
  });

  it('stays the same Screen when it moves to another Media, and is another once opened again', async () => {
    const {result, rerender, unmount} = openPlayer('first');
    await waitUntilPlaying(result, 'first');
    rerender('second');
    expect(result.current).toEqual({status: 'loading'});
    await waitUntilPlaying(result, 'second');

    const screenIds = new Set(plays.map(play => play.screen_id));
    expect(screenIds.size).toBe(1);
    expect([...screenIds][0]).toMatch(
      /^[\da-f]{8}-[\da-f]{4}-4[\da-f]{3}-8[\da-f]{3}-[\da-f]{12}$/,
    );

    unmount();
    const reopened = openPlayer('second');
    await waitUntilPlaying(reopened.result, 'second');
    expect(screenIds).not.toContain(plays.at(-1)?.screen_id);
  });

  it('stops for good once the User plays elsewhere, without taking the session back', async () => {
    const {result} = openPlayer('first');
    await waitUntilPlaying(result, 'first');
    const playCount = plays.length;

    playElsewhere();
    await hearOfTheSession();
    await waitFor(() => {
      expect(result.current).toEqual({status: 'playingElsewhere'});
    });
    // Then the other Player's session is gone too
    session = null;
    await hearOfTheSession();

    expect(result.current).toEqual({status: 'playingElsewhere'});
    expect(plays).toHaveLength(playCount);
  });

  it('hears of another Player that took the session before the API answered', async () => {
    answerPlay = async mediaId => {
      playElsewhere();
      return Response.json({screen: 'player', playback: playbackOf(mediaId)});
    };

    const {result} = openPlayer('first');

    await waitFor(() => {
      expect(result.current).toEqual({status: 'playingElsewhere'});
    });
  });

  it('ignores the session until the API answers that it plays', async () => {
    playElsewhere();
    let answer: () => void = () => undefined;
    const answered = new Promise<void>(resolve => {
      answer = resolve;
    });
    answerPlay = async mediaId => {
      await answered;
      return Response.json({screen: 'player', playback: playbackOf(mediaId)});
    };

    const {result} = openPlayer('first');
    await vi.waitUntil(() => plays.length > 0);
    await hearOfTheSession();
    expect(result.current).toEqual({status: 'loading'});

    answer();
    await waitUntilPlaying(result, 'first');
  });

  it('fails without trying again', async () => {
    answerPlay = () => Promise.reject(new TypeError('Failed to fetch'));

    const {result} = openPlayer('first');
    await waitFor(() => {
      expect(result.current.status).toBe('failed');
    });
    const playCount = plays.length;
    await queryClient.invalidateQueries();

    expect(plays).toHaveLength(playCount);
  });
});
