// @vitest-environment jsdom

import {QueryClientProvider} from '@tanstack/react-query';
import {
  createMemoryHistory,
  createRootRoute,
  createRouter,
  RouterContextProvider,
} from '@tanstack/react-router';
import type {PosterContent, ReadyRequest} from '@watchclub/api';
import {playStateQuery} from '@watchclub/core/contents/play-state';
import {createI18n} from '@watchclub/core/l10n';
import {playbackSessionQuery} from '@watchclub/core/playback-sessions/playback-session';
import {createQueryClient} from '@watchclub/core/query-client';
import {renderToStaticMarkup} from 'react-dom/server';
import {I18nextProvider} from 'react-i18next';
import {describe, expect, it} from 'vitest';
import {MyRequestsContent} from '@/components/requests/my-requests';

/** A Movie in the Library, which lea recommended to the User. */
const COMET: PosterContent = {
  id: 'comet',
  // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
  content_type: 'movie',
  external_id: '9000001',
  title: 'Comet',
  poster: null,
  release_date: '2003-10-08',
  rating: 7.9,
  original_language: 'fr',
  recommenders: [{id: 'lea', username: 'lea', profile_picture_id: null}],
  // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
};

/** Returns My Requests with only this ready request, whose Content the User watched. */
function showReady(request: ReadyRequest): HTMLElement {
  const queryClient = createQueryClient();
  queryClient.setQueryData(playbackSessionQuery.queryKey, null);
  queryClient.setQueryData(playStateQuery(request.content.id).queryKey, {
    availability: {kind: 'in_library'},
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    watch_progress: {status: 'watched', next_media: null, can_mark_watched: true, percent: 100},
  });
  const router = createRouter({
    routeTree: createRootRoute(),
    history: createMemoryHistory(),
  });

  const page = document.createElement('div');
  page.innerHTML = renderToStaticMarkup(
    <I18nextProvider i18n={createI18n('en-US')}>
      <QueryClientProvider client={queryClient}>
        <RouterContextProvider router={router}>
          <MyRequestsContent
            myRequests={{status: 'done', ready: [request], onTheWay: [], retry: () => undefined}}
          />
        </RouterContextProvider>
      </QueryClientProvider>
    </I18nextProvider>,
  );
  return page;
}

describe('MyRequestsContent', () => {
  it("shows a ready Content's rating, language, year, badge and recommenders", () => {
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    const card = showReady({content: COMET, is_unseen: false}).querySelector('li');

    expect(card?.textContent).toContain('7.9');
    expect(card?.textContent).toContain('🇫🇷');
    expect(card?.textContent).toContain('2003');
    expect(card?.querySelector('[aria-label="Watched"]')).not.toBeNull();
    expect(card?.querySelector('[aria-label="Recommended by lea"]')).not.toBeNull();
    expect(card?.textContent).not.toContain('New');
  });

  it('shows only the title of a Content without a rating, language or date', () => {
    const content: PosterContent = {
      ...COMET,
      // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
      release_date: null,
      rating: null,
      original_language: null,
      // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
    };
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    const card = showReady({content, is_unseen: false}).querySelector('li');

    const title = [...(card?.querySelectorAll('span') ?? [])].find(
      span => span.textContent === 'Comet' && span.children.length === 0,
    );
    expect(title).toBeDefined();
    expect(title?.nextElementSibling).toBeNull();
  });

  it('marks an Unseen one as new', () => {
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    const card = showReady({content: COMET, is_unseen: true}).querySelector('li');

    expect(card?.textContent).toContain('New');
  });
});
