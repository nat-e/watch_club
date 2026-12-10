import type {QueryClient} from '@tanstack/react-query';
import {type Availability, client} from '@watchclub/api';
import {afterEach, describe, expect, it, vi} from 'vitest';
import {createQueryClient} from '../../src/query-client';
import {
  availabilityQuery,
  downloadedPercent,
  MAX_AVAILABILITIES_PER_CALL,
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
    for (const call of calls.contentIds) {
      expect(call.length).toBeLessThanOrEqual(MAX_AVAILABILITIES_PER_CALL);
    }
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
