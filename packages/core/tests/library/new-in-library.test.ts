import {client, type LibraryContent, type NewContents} from '@watchclub/api';
import {afterEach, describe, expect, it, vi} from 'vitest';
import {createI18n} from '../../src/l10n';
import {newInLibraryQuery, newInLibraryRows} from '../../src/library/new-in-library';
import {createQueryClient} from '../../src/query-client';

// biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
const EMPTY_LIBRARY: NewContents = {movies_and_tv_shows: [], sports_events: [], books: []};

/** Returns a Content with this title. */
function content(contentType: LibraryContent['content_type'], title: string): LibraryContent {
  return {
    id: title,
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    content_type: contentType,
    external_id: '9000001',
    title,
    poster: null,
    release_date: null,
    rating: null,
    original_language: null,
    recommenders: [],
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  };
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('newInLibraryRows', () => {
  const t = createI18n('en-US').getFixedT('en-US', 'core');

  it('shows movies and TV shows, then sports events, then books', () => {
    const movie = content('movie', 'Night Shift');
    const sportsEvent = content('sports_event', 'Harbor Cup');
    const book = content('book', 'Sandglass');

    expect(
      newInLibraryRows(
        // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
        {books: [book], sports_events: [sportsEvent], movies_and_tv_shows: [movie]},
        'Movie Night',
        t,
      ),
    ).toEqual([
      {id: 'movies_and_tv_shows', title: 'New on Movie Night', contents: [movie]},
      {id: 'sports_events', title: 'New sports events', contents: [sportsEvent]},
      {id: 'books', title: 'New books', contents: [book]},
    ]);
  });

  it('leaves out the rows without Content', () => {
    const book = content('book', 'Sandglass');

    const rows = newInLibraryRows({...EMPTY_LIBRARY, books: [book]}, 'Movie Night', t);

    expect(rows.map(row => row.id)).toEqual(['books']);
  });

  it('has no rows when the Library is empty', () => {
    expect(newInLibraryRows(EMPTY_LIBRARY, 'Movie Night', t)).toEqual([]);
  });
});

describe('newInLibraryQuery', () => {
  // As in the mobile app, which learns the address once its modules loaded
  it('asks the Instance whose address was set after the module loaded', async () => {
    client.setConfig({baseUrl: 'https://watchclub.example.com'});
    const urls: string[] = [];
    vi.stubGlobal('fetch', (request: Request) => {
      urls.push(request.url);
      return Promise.resolve(Response.json(EMPTY_LIBRARY));
    });

    await createQueryClient().fetchQuery(newInLibraryQuery);

    expect(urls).toEqual(['https://watchclub.example.com/api/library/new']);
  });
});
