// @vitest-environment jsdom

import {QueryClientProvider} from '@tanstack/react-query';
import {
  createMemoryHistory,
  createRootRoute,
  createRoute,
  createRouter,
  RouterContextProvider,
} from '@tanstack/react-router';
import {client, getInstanceOptions, type Instance} from '@watchclub/api';
import type {SearchFilters} from '@watchclub/core/contents/search';
import {createQueryClient} from '@watchclub/core/query-client';
import {act} from 'react';
import {createRoot, type Root} from 'react-dom/client';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {SearchField} from '@/components/contents/search-field';
import {Localization} from '@/l10n';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

const INSTANCE: Instance = {
  name: 'WatchClub',
  version: '0.1.0',
  // biome-ignore-start lint/style/useNamingConvention: the API uses snake_case field names
  needs_setup: false,
  web_sentry_dsn: null,
  mobile_sentry_dsn: null,
  sentry_environment: 'production',
  // biome-ignore-end lint/style/useNamingConvention: the API uses snake_case field names
};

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
  stubWindowWidth('computer');
  queryClient = createQueryClient();
  queryClient.setQueryData(getInstanceOptions().queryKey, INSTANCE);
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

/** Makes the window as wide as a computer's or a phone's, for `matchMedia`, which jsdom doesn't have. */
function stubWindowWidth(width: 'computer' | 'phone'): void {
  vi.stubGlobal('matchMedia', () => ({
    matches: width === 'phone',
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
  }));
}

/**
 * Shows the field in a page with these filters and this query, which only the search page has, or
 * changes those of the page.
 */
async function showInPage(filters: SearchFilters, query = ''): Promise<void> {
  await act(() => {
    root.render(
      <QueryClientProvider client={queryClient}>
        <Localization>
          <RouterContextProvider router={router}>
            <SearchField query={query} filters={filters} />
          </RouterContextProvider>
        </Localization>
      </QueryClientProvider>,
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

/** Presses the back arrow, which closes the full-screen search. */
async function pressBackArrow(): Promise<void> {
  await act(() => {
    document.querySelector<HTMLElement>('[aria-label="Close search"]')?.click();
  });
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

  it.each([
    {page: 'Browse', query: ''},
    {page: 'the search page', query: 'harbor'},
  ])("goes back to $page's query and filters with the back arrow", async ({query}) => {
    stubWindowWidth('phone');
    await showInPage({contentType: 'book', inLibrary: true}, query);
    await type('lighthouse');
    await pressChip('Movies');
    await pressChip('On WatchClub');
    await pressBackArrow();

    expect(field().getAttribute('aria-expanded')).toBe('false');
    expect(field().value).toBe(query);

    await type('lighthouse');
    expect(pickedType()).toBe('Books');
    expect(document.querySelector('[aria-pressed="true"]')?.textContent).toBe('On WatchClub');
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
