import {QueryClient} from '@tanstack/react-query';
import {client, type MyRequests} from '@watchclub/api';
import {afterEach, describe, expect, it, vi} from 'vitest';
import {
  downloadedPercent,
  markRequestsSeen,
  myRequestsQuery,
  reloadMyRequests,
  unseenCountQuery,
} from '../../src/requests/requests';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

/** My Requests, with one ready and one on the way, both Unseen or both seen. */
function myRequests({isUnseen}: {isUnseen: boolean}): MyRequests {
  // biome-ignore-start lint/style/useNamingConvention: the API uses snake_case field names
  return {
    ready: [
      {
        content: {
          id: '0190c0de-0000-7000-8000-000000000001',
          content_type: 'movie',
          external_id: '1',
          title: 'Example Movie',
          poster: null,
        },
        is_unseen: isUnseen,
      },
    ],
    on_the_way: [
      {
        content: {
          id: '0190c0de-0000-7000-8000-000000000002',
          content_type: 'movie',
          external_id: '2',
          title: 'Example Movie 2',
          poster: null,
        },
        episodes: null,
        is_unseen: isUnseen,
        status: {kind: 'searching'},
      },
    ],
  };
  // biome-ignore-end lint/style/useNamingConvention: the API uses snake_case field names
}

/** Returns the app's queries once it loaded My Requests, and the number of Unseen ones. */
function loadedQueries({isUnseen}: {isUnseen: boolean}): QueryClient {
  const queryClient = new QueryClient();
  queryClient.setQueryData(myRequestsQuery.queryKey, myRequests({isUnseen}));
  queryClient.setQueryData(unseenCountQuery.queryKey, {count: isUnseen ? 2 : 0});
  return queryClient;
}

/** Answers each request with the status, and returns their methods and paths. */
function answerRequests(status: number): string[] {
  const received: string[] = [];
  vi.stubGlobal('fetch', (request: Request) => {
    received.push(`${request.method} ${new URL(request.url).pathname}`);
    return Promise.resolve(
      status === 204 ? new Response(null, {status}) : Response.json({code: 'internal'}, {status}),
    );
  });
  return received;
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('markRequestsSeen', () => {
  it('saves that the User saw the Unseen ones, then clears them and reloads their number', async () => {
    const received = answerRequests(204);
    const queryClient = loadedQueries({isUnseen: true});

    await markRequestsSeen(queryClient);

    expect(received).toEqual(['POST /api/me/requests/seen']);
    expect(queryClient.getQueryData(myRequestsQuery.queryKey)).toEqual(
      myRequests({isUnseen: false}),
    );
    expect(queryClient.getQueryState(unseenCountQuery.queryKey)?.isInvalidated).toBe(true);
  });

  it('does nothing when My Requests shows no Unseen one, or has not loaded', async () => {
    const received = answerRequests(204);

    await markRequestsSeen(loadedQueries({isUnseen: false}));
    await markRequestsSeen(new QueryClient());

    expect(received).toEqual([]);
  });

  it('leaves them Unseen when saving fails', async () => {
    answerRequests(500);
    const queryClient = loadedQueries({isUnseen: true});

    await markRequestsSeen(queryClient);

    expect(queryClient.getQueryData(myRequestsQuery.queryKey)).toEqual(
      myRequests({isUnseen: true}),
    );
    expect(queryClient.getQueryState(unseenCountQuery.queryKey)?.isInvalidated).toBe(false);
  });
});

describe('reloadMyRequests', () => {
  it('reloads My Requests and the number of Unseen ones', async () => {
    const queryClient = loadedQueries({isUnseen: true});

    await reloadMyRequests(queryClient);

    expect(queryClient.getQueryState(myRequestsQuery.queryKey)?.isInvalidated).toBe(true);
    expect(queryClient.getQueryState(unseenCountQuery.queryKey)?.isInvalidated).toBe(true);
  });
});

describe('downloadedPercent', () => {
  it('is how much is done while downloading, and null otherwise', () => {
    expect(downloadedPercent({kind: 'downloading', percent: 52})).toBe(52);
    expect(downloadedPercent({kind: 'importing'})).toBeNull();
  });
});
