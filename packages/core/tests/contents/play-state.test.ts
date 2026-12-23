import type {QueryClient} from '@tanstack/react-query';
import {client, type PlayState} from '@watchclub/api';
import openApiDocument from '@watchclub/api/openapi.json' with {type: 'json'};
import {afterEach, describe, expect, it, vi} from 'vitest';
import {MAX_CONTENTS_PER_CALL, playStateQuery} from '../../src/contents/play-state';
import {createQueryClient} from '../../src/query-client';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

const REQUESTABLE: PlayState = {
  availability: {kind: 'requestable'},
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  watch_progress: {status: 'not_started', next_media: null, percent: null, can_mark_watched: true},
};

/** The Contents of each call the API answered, so a test sees how they were bundled. */
interface AnsweredCalls {
  contentIds: string[][];
}

/**
 * Answers every call about Contents with their play state, and keeps the ids each call asked
 * about.
 */
function answerPlayStates(playState: PlayState = REQUESTABLE): AnsweredCalls {
  const calls: AnsweredCalls = {contentIds: []};
  vi.stubGlobal('fetch', (request: Request) => {
    const contentIds = new URL(request.url).searchParams.getAll('content_ids');
    calls.contentIds.push(contentIds);
    const answer = Object.fromEntries(contentIds.map(contentId => [contentId, playState]));
    return Promise.resolve(Response.json(answer));
  });
  return calls;
}

/** Reads each Content's play state, as the buttons of one screen do while it renders. */
function readPlayStates(queryClient: QueryClient, contentIds: string[]) {
  return Promise.all(contentIds.map(id => queryClient.fetchQuery(playStateQuery(id))));
}

/** Returns the ids of `count` Contents, such as `content-1` */
function contentIds(count: number): string[] {
  return Array.from({length: count}, (_, index) => `content-${index + 1}`);
}

/** Returns the most Contents one call may ask about, as the API's document gives it. */
function maxContentsPerCall(): number {
  const {parameters} = openApiDocument.paths['/api/contents/play-state'].get;
  const askedIds = parameters.find(parameter => parameter.name === 'content_ids');
  if (askedIds === undefined) {
    throw new Error('the API no longer takes content_ids');
  }
  return askedIds.schema.maxItems;
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('playStateQuery', () => {
  it('asks the API about the Contents of the same tick in one call', async () => {
    const calls = answerPlayStates();
    const queryClient = createQueryClient();

    const playStates = await readPlayStates(queryClient, ['comet', 'adrift', 'sandglass']);

    expect(playStates).toEqual([REQUESTABLE, REQUESTABLE, REQUESTABLE]);
    expect(calls.contentIds).toEqual([['comet', 'adrift', 'sandglass']]);
  });

  it('splits a burst into calls the API accepts', async () => {
    const calls = answerPlayStates();
    const queryClient = createQueryClient();

    await readPlayStates(queryClient, contentIds(120));

    expect(calls.contentIds.map(call => call.length)).toEqual([50, 50, 20]);
  });

  it('asks about no more Contents than the API accepts', () => {
    expect(MAX_CONTENTS_PER_CALL).toBeLessThanOrEqual(maxContentsPerCall());
  });

  it('fails every Content of a call the API refused', async () => {
    vi.stubGlobal('fetch', () =>
      Promise.resolve(
        Response.json({code: 'not_found', message: 'Unknown Content'}, {status: 422}),
      ),
    );
    const queryClient = createQueryClient();

    const playStates = readPlayStates(queryClient, ['comet', 'adrift']);

    await expect(playStates).rejects.toThrow('Unknown Content');
  });

  it('fails the Contents the API left out of its answer', async () => {
    vi.stubGlobal('fetch', () => Promise.resolve(Response.json({comet: REQUESTABLE})));
    const queryClient = createQueryClient();

    await expect(queryClient.fetchQuery(playStateQuery('comet'))).resolves.toEqual(REQUESTABLE);
    await expect(queryClient.fetchQuery(playStateQuery('adrift'))).rejects.toThrow(
      'The API answered about other Contents',
    );
  });

  it('asks again for each query client, so a batch never crosses a sign-out', async () => {
    const calls = answerPlayStates();
    const signedInUser = createQueryClient();
    const nextUser = createQueryClient();

    await Promise.all([
      readPlayStates(signedInUser, ['comet']),
      readPlayStates(nextUser, ['adrift']),
    ]);

    expect(calls.contentIds).toEqual([['comet'], ['adrift']]);
  });
});
