// @vitest-environment jsdom

import {QueryClientProvider} from '@tanstack/react-query';
import {
  createMemoryHistory,
  createRootRoute,
  createRoute,
  createRouter,
  RouterContextProvider,
} from '@tanstack/react-router';
import {client, getInstanceQueryKey} from '@watchclub/api';
import type {SearchFilters} from '@watchclub/core/contents/search';
import {createI18n} from '@watchclub/core/l10n';
import {createQueryClient} from '@watchclub/core/query-client';
import {act} from 'react';
import {createRoot, type Root} from 'react-dom/client';
import {I18nextProvider} from 'react-i18next';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {SearchField} from '@/components/contents/search-field';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

/** Creates a router with the search page, which Enter opens. */
function createTestRouter() {
  const rootRoute = createRootRoute();
  const searchPage = createRoute({getParentRoute: () => rootRoute, path: '/search'});
  return createRouter({
    routeTree: rootRoute.addChildren([searchPage]),
    history: createMemoryHistory({initialEntries: ['/browse']}),
  });
}

let root: Root;
let router: ReturnType<typeof createTestRouter>;
let queryClient: ReturnType<typeof createQueryClient>;

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  // The API never answers: the tests only look at the field
  vi.stubGlobal('fetch', () => new Promise(() => undefined));
  // jsdom has none of these. The window is as wide as a computer's
  vi.stubGlobal('matchMedia', () => ({
    matches: false,
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
  }));
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe = () => undefined;
      unobserve = () => undefined;
      disconnect = () => undefined;
    },
  );
  queryClient = createQueryClient();
  queryClient.setQueryData(getInstanceQueryKey(), {name: 'WatchClub'});
  router = createTestRouter();
  const page = document.createElement('div');
  document.body.append(page);
  root = createRoot(page);
});

afterEach(async () => {
  await act(() => {
    root.unmount();
  });
  document.body.replaceChildren();
  queryClient.clear();
  vi.unstubAllGlobals();
});

/** Shows the field in a page with no query and these filters, or changes the filters of the page. */
async function showInPage(filters: SearchFilters): Promise<void> {
  await act(() => {
    root.render(
      <I18nextProvider i18n={createI18n('en-US')}>
        <QueryClientProvider client={queryClient}>
          <RouterContextProvider router={router}>
            <SearchField query="" filters={filters} />
          </RouterContextProvider>
        </QueryClientProvider>
      </I18nextProvider>,
    );
  });
}

function field(): HTMLInputElement {
  const input = document.querySelector<HTMLInputElement>('[role="combobox"]');
  if (!input) {
    throw new Error('the search field is missing');
  }
  return input;
}

/** Types the text in the field, which opens its drop-down. */
async function type(text: string): Promise<void> {
  await act(() => {
    field().focus();
    // React only sees a change made through the element's own setter
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set?.call(field(), text);
    field().dispatchEvent(new InputEvent('input', {bubbles: true}));
  });
}

/** Returns the name of the Content Type picked in the drop-down, such as "Movies". */
function pickedType(): string | null | undefined {
  return document.querySelector('[role="radio"][aria-checked="true"]')?.textContent;
}

/** Presses the chip of the drop-down with this name. */
async function pressChip(name: string): Promise<void> {
  const chip = [...document.querySelectorAll<HTMLElement>('[role="radio"], button')].find(
    element => element.textContent === name,
  );
  await act(() => {
    chip?.click();
  });
}

describe('SearchField', () => {
  it("starts on the page's Content Type", async () => {
    await showInPage({contentType: 'book', inLibrary: false});
    await type('harbor');

    expect(pickedType()).toBe('Books');
  });

  it("follows the page's Content Type, and keeps the typed text", async () => {
    await showInPage({contentType: 'movie', inLibrary: false});
    await type('harbor');
    await showInPage({contentType: 'tv_show', inLibrary: false});

    expect(pickedType()).toBe('TV shows');
    expect(field().value).toBe('harbor');
  });

  it('keeps what the User picks while the page stays the same, without changing it', async () => {
    await showInPage({contentType: 'movie', inLibrary: false});
    await type('harbor');
    await pressChip('Books');
    // The same filters, in another object, as each render of the page gives
    await showInPage({contentType: 'movie', inLibrary: false});

    expect(pickedType()).toBe('Books');
    expect(router.history.location.href).toBe('/browse');
  });

  it("opens the search page with the field's filters on Enter", async () => {
    await showInPage({contentType: 'movie', inLibrary: false});
    await type(' harbor ');
    await pressChip('Books');
    await pressChip('On WatchClub');
    await act(async () => {
      field().form?.requestSubmit();
      await Promise.resolve();
    });

    await vi.waitFor(() => {
      expect(router.history.location.pathname).toBe('/search');
    });
    expect(Object.fromEntries(new URLSearchParams(router.history.location.search))).toEqual({
      query: 'harbor',
      contentType: 'book',
      inLibrary: 'true',
    });
  });
});
