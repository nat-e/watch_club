// @vitest-environment jsdom
import {QueryClient, QueryClientProvider} from '@tanstack/react-query';
import type {Availability, ContentType, Locale} from '@watchclub/api';
import {act, useEffect} from 'react';
import {createRoot, type Root} from 'react-dom/client';
import {I18nextProvider} from 'react-i18next';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {playStateQuery} from '../../src/contents/play-state';
import {createI18n} from '../../src/l10n';
import {downloadedPercent, type PlayOrRequest, usePlayOrRequest} from '../../src/requests/requests';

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
    const offer = await offerOf(contentType, {kind: 'not_requestable'}, locale);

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

describe('downloadedPercent', () => {
  it('is how much is done while downloading, and null otherwise', () => {
    expect(downloadedPercent({kind: 'downloading', percent: 52})).toBe(52);
    expect(downloadedPercent({kind: 'importing'})).toBeNull();
  });
});
