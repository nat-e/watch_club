// @vitest-environment jsdom
import {QueryClient, QueryClientProvider} from '@tanstack/react-query';
import {
  type Availability,
  type ContentType,
  client,
  type Locale,
  type MyRequests,
} from '@watchclub/api';
import {act, useEffect} from 'react';
import {createRoot, type Root} from 'react-dom/client';
import {I18nextProvider} from 'react-i18next';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {playStateQuery} from '../../src/contents/play-state';
import {createI18n} from '../../src/l10n';
import {
  downloadedPercent,
  markRequestsSeen,
  myRequestsQuery,
  type PlayOrRequest,
  reloadMyRequests,
  unseenCountQuery,
  usePlayOrRequest,
} from '../../src/requests/requests';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

let queryClient: QueryClient;
let root: Root;

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  // The API never answers: each test sets what a Content offers
  vi.stubGlobal('fetch', () => new Promise(() => undefined));
  queryClient = new QueryClient({defaultOptions: {queries: {staleTime: 'static'}}});
  root = createRoot(document.createElement('div'));
});

afterEach(async () => {
  await act(() => {
    root.unmount();
  });
  queryClient.clear();
  vi.unstubAllGlobals();
});

/** The Play or Request button of the Content Comet, which draws nothing and passes its offer on. */
function Button({
  contentType,
  onOffer,
}: {
  contentType: ContentType;
  onOffer: (offer: PlayOrRequest) => void;
}) {
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  const offer = usePlayOrRequest({id: 'comet', title: 'Comet', content_type: contentType});
  useEffect(() => {
    onOffer(offer);
  });
  return null;
}

/**
 * Returns what the Play or Request button of a Content of this type offers in the Locale, once the
 * API answered this availability, or while it loads for null.
 */
async function offerOf(
  contentType: ContentType,
  availability: Availability | null,
  locale: Locale = 'en-US',
): Promise<PlayOrRequest | undefined> {
  if (availability !== null) {
    queryClient.setQueryData(playStateQuery('comet').queryKey, {
      availability,
      // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
      watch_progress: {
        status: 'not_started',
        next_media: null,
        percent: null,
        can_mark_watched: true,
      },
      // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
    });
  }

  let offer: PlayOrRequest | undefined;
  await act(() => {
    root.render(
      <I18nextProvider i18n={createI18n(locale)}>
        <QueryClientProvider client={queryClient}>
          <Button
            contentType={contentType}
            onOffer={current => {
              offer = current;
            }}
          />
        </QueryClientProvider>
      </I18nextProvider>,
    );
  });
  return offer;
}

describe('usePlayOrRequest', () => {
  it.each<[Locale, ContentType, string]>([
    ['en-US', 'movie', 'This instance cannot request movies'],
    ['en-US', 'tv_show', 'This instance cannot request TV shows'],
    ['en-US', 'sports_event', 'This instance cannot request sports events'],
    ['en-US', 'book', 'This instance cannot request books'],
    ['fr-FR', 'movie', 'Impossible de demander des films sur cette instance'],
    ['fr-FR', 'tv_show', 'Impossible de demander des séries sur cette instance'],
    ['fr-FR', 'sports_event', 'Impossible de demander des événements sportifs sur cette instance'],
    ['fr-FR', 'book', 'Impossible de demander des livres sur cette instance'],
    ['pl-PL', 'movie', 'Na tej instancji nie można prosić o filmy'],
    ['pl-PL', 'tv_show', 'Na tej instancji nie można prosić o seriale'],
    ['pl-PL', 'sports_event', 'Na tej instancji nie można prosić o wydarzenia sportowe'],
    ['pl-PL', 'book', 'Na tej instancji nie można prosić o książki'],
  ])('says in %s that no Source can download a %s', async (locale, contentType, reason) => {
    const offer = await offerOf(
      contentType,
      {kind: 'not_requestable', reason: 'no_source'},
      locale,
    );

    expect(offer).toMatchObject({kind: 'request', action: null, disabledReason: reason});
  });

  it.each<[Locale, string]>([
    ['en-US', 'This content is protected by copyright and cannot be requested'],
    ['fr-FR', "Ce contenu est protégé par le droit d'auteur et ne peut pas être demandé"],
    ['pl-PL', 'Ta pozycja jest chroniona prawem autorskim i nie można o nią poprosić'],
  ])('says in %s that a Content is protected by copyright', async (locale, reason) => {
    const offer = await offerOf(
      'movie',
      {kind: 'not_requestable', reason: 'not_open_content'},
      locale,
    );

    expect(offer).toMatchObject({kind: 'request', action: null, disabledReason: reason});
  });

  it('requests a Content that a Source can download', async () => {
    const offer = await offerOf('book', {kind: 'requestable'});

    expect(offer).toMatchObject({
      kind: 'request',
      action: expect.any(Function),
      disabledReason: null,
    });
  });

  it('gives no reason while the app loads what the Content offers', async () => {
    const offer = await offerOf('book', /* availability= */ null);

    expect(offer).toMatchObject({kind: 'request', action: null, disabledReason: null});
  });
});

/** Returns My Requests, with one ready and one on the way, both Unseen or both seen. */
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
          release_date: null,
          rating: null,
          original_language: null,
          recommenders: [],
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

/** Fills the app's queries as once it loaded My Requests, and the number of Unseen ones. */
function loadMyRequests({isUnseen}: {isUnseen: boolean}): void {
  queryClient.setQueryData(myRequestsQuery.queryKey, myRequests({isUnseen}));
  queryClient.setQueryData(unseenCountQuery.queryKey, {count: isUnseen ? 2 : 0});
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

describe('markRequestsSeen', () => {
  it('saves that the User saw the Unseen ones, then clears them and reloads their number', async () => {
    const received = answerRequests(204);
    loadMyRequests({isUnseen: true});

    await markRequestsSeen(queryClient);

    expect(received).toEqual(['POST /api/me/requests/seen']);
    expect(queryClient.getQueryData(myRequestsQuery.queryKey)).toEqual(
      myRequests({isUnseen: false}),
    );
    expect(queryClient.getQueryState(unseenCountQuery.queryKey)?.isInvalidated).toBe(true);
  });

  it('does nothing when My Requests shows no Unseen one, or has not loaded', async () => {
    const received = answerRequests(204);

    await markRequestsSeen(queryClient);
    loadMyRequests({isUnseen: false});
    await markRequestsSeen(queryClient);

    expect(received).toEqual([]);
  });

  it('leaves them Unseen when saving fails', async () => {
    answerRequests(500);
    loadMyRequests({isUnseen: true});

    await markRequestsSeen(queryClient);

    expect(queryClient.getQueryData(myRequestsQuery.queryKey)).toEqual(
      myRequests({isUnseen: true}),
    );
    expect(queryClient.getQueryState(unseenCountQuery.queryKey)?.isInvalidated).toBe(false);
  });
});

describe('reloadMyRequests', () => {
  it('reloads My Requests and the number of Unseen ones', async () => {
    loadMyRequests({isUnseen: true});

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
