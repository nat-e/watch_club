import type {QueryClient} from '@tanstack/react-query';
import {type Availability, client} from '@watchclub/api';
import openApiDocument from '@watchclub/api/openapi.json' with {type: 'json'};
import {afterEach, describe, expect, it, vi} from 'vitest';
import {createQueryClient} from '../../src/query-client';
import {
  availabilityQuery,
  downloadedPercent,
  MAX_CONTENTS_PER_CALL,
} from '../../src/requests/requests';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

const REQUESTABLE: Availability = {kind: 'requestable'};

/** The Contents of each call the API answered, so a test sees how they were bundled. */
interface AnsweredCalls {
  contentIds: string[][];
}

/**
 * Answers every call about Contents with what they offer, and keeps the ids each call asked
 * about.
 */
function answerAvailabilities(availability: Availability = REQUESTABLE): AnsweredCalls {
  const calls: AnsweredCalls = {contentIds: []};
  vi.stubGlobal('fetch', (request: Request) => {
    const contentIds = new URL(request.url).searchParams.getAll('content_ids');
    calls.contentIds.push(contentIds);
    const answer = Object.fromEntries(contentIds.map(contentId => [contentId, availability]));
    return Promise.resolve(Response.json(answer));
  });
  return calls;
}

/** Reads what each Content offers, as the buttons of one screen do while it renders. */
function readAvailabilities(queryClient: QueryClient, contentIds: string[]) {
  return Promise.all(contentIds.map(id => queryClient.fetchQuery(availabilityQuery(id))));
}

/** The ids of `count` Contents, such as `content-1` */
function contentIds(count: number): string[] {
  return Array.from({length: count}, (_, index) => `content-${index + 1}`);
}

/** Returns the most Contents one call may ask about, as the API's document gives it. */
function maxContentsPerCall(): number {
  const {parameters} = openApiDocument.paths['/api/contents/availability'].get;
  const askedIds = parameters.find(parameter => parameter.name === 'content_ids');
  if (askedIds === undefined) {
    throw new Error('the API no longer takes content_ids');
  }
  return askedIds.schema.maxItems;
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('availabilityQuery', () => {
  it('asks the API about the Contents of the same tick in one call', async () => {
    const calls = answerAvailabilities();
    const queryClient = createQueryClient();

    const availabilities = await readAvailabilities(queryClient, ['matrix', 'alien', 'dune']);

    expect(availabilities).toEqual([REQUESTABLE, REQUESTABLE, REQUESTABLE]);
    expect(calls.contentIds).toEqual([['matrix', 'alien', 'dune']]);
  });

  it('splits a burst into calls the API accepts', async () => {
    const calls = answerAvailabilities();
    const queryClient = createQueryClient();

    await readAvailabilities(queryClient, contentIds(120));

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

    const availabilities = readAvailabilities(queryClient, ['matrix', 'alien']);

    await expect(availabilities).rejects.toThrow('Unknown Content');
  });

  it('fails the Contents the API left out of its answer', async () => {
    vi.stubGlobal('fetch', () => Promise.resolve(Response.json({matrix: REQUESTABLE})));
    const queryClient = createQueryClient();

    await expect(queryClient.fetchQuery(availabilityQuery('matrix'))).resolves.toEqual(REQUESTABLE);
    await expect(queryClient.fetchQuery(availabilityQuery('alien'))).rejects.toThrow(
      'The API answered about other Contents',
    );
  });

  it('asks again for each query client, so a batch never crosses a sign-out', async () => {
    const calls = answerAvailabilities();
    const signedInUser = createQueryClient();
    const nextUser = createQueryClient();

    await Promise.all([
      readAvailabilities(signedInUser, ['matrix']),
      readAvailabilities(nextUser, ['alien']),
    ]);

    expect(calls.contentIds).toEqual([['matrix'], ['alien']]);
  });
});

describe('downloadedPercent', () => {
  it('is how much is done while downloading, and null otherwise', () => {
    expect(downloadedPercent({kind: 'downloading', percent: 52})).toBe(52);
    expect(downloadedPercent({kind: 'importing'})).toBeNull();
  });
});
