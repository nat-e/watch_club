import {InfiniteQueryObserver} from '@tanstack/react-query';
import {
  client,
  type FeedContent,
  type FeedEntry,
  type FeedPage,
  type Locale,
  type MediaNumbers,
} from '@watchclub/api';
import {afterEach, describe, expect, it, vi} from 'vitest';
import {
  activityFeedQuery,
  type FeedEntryRow,
  feedEntryRow,
} from '../../src/activity-feed/activity-feed';
import {createI18n} from '../../src/l10n';
import {createQueryClient} from '../../src/query-client';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
/** The one Media of a Movie or a Sports Event */
const WHOLE_CONTENT: MediaNumbers = {group_number: null, number_in_group: null};

/** Returns an Episode of season 1. */
function episode(number: number): MediaNumbers {
  return {group_number: 1, number_in_group: number};
}

/** Returns a Content of which the User finished these Media. */
function finished(title: string, media: MediaNumbers[] = [WHOLE_CONTENT]): FeedContent {
  return {id: title, content_type: 'movie', external_id: title, title, poster: null, media};
}

/** Returns an entry of remy's with these Contents, as the API sends it: with 4 of them at most. */
function entryOf(contents: FeedContent[], id = 'entry'): FeedEntry {
  return {
    id,
    user: {id: 'remy', username: 'remy', profile_picture_id: null},
    latest_at: '2026-12-26T20:00:00Z',
    contents: contents.slice(0, 4),
    content_count: contents.length,
  };
}
// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case

/** Returns the entry's line, as this User reads it two hours later. */
function rowFor(entry: FeedEntry, userId = 'ada', locale: Locale = 'en-US'): FeedEntryRow {
  const i18n = createI18n(locale, 'test', {'en-US': {}, 'fr-FR': {}, 'pl-PL': {}});
  return feedEntryRow(entry, userId, {
    t: i18n.getFixedT(locale, 'core'),
    language: locale,
    now: Date.parse('2026-12-26T22:00:00Z'),
  });
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('feedEntryRow', () => {
  it("says when, and whether it's the User's own", () => {
    const entry = entryOf([finished('Example Movie')]);

    expect(rowFor(entry)).toMatchObject({isYours: false, time: '2 hours ago'});
    expect(rowFor(entry, 'remy', 'fr-FR')).toMatchObject({isYours: true, time: 'il y a 2 heures'});
  });

  it('names one Episode by its code, and counts several', () => {
    const entry = entryOf([
      finished('Example Movie'),
      finished('Night Shift', [episode(2)]),
      finished('Corner Booth', [episode(1), episode(2), episode(5)]),
    ]);

    expect(rowFor(entry).contentList).toBe(
      'Example Movie, Night Shift S01E02, and Corner Booth (3 episodes)',
    );
    expect(rowFor(entry, 'ada', 'fr-FR').contentList).toBe(
      'Example Movie, Night Shift S01E02 et Corner Booth (3 épisodes)',
    );
  });

  it('names up to 4 Contents', () => {
    const row = rowFor(entryOf(['One', 'Two', 'Three', 'Four'].map(title => finished(title))));

    expect(row.contentList).toBe('One, Two, Three, and Four');
    expect(row.contents).toHaveLength(4);
    expect(row.moreCount).toBe(0);
  });

  it('names 3 of 5 Contents, and counts the others', () => {
    const entry = entryOf(['One', 'Two', 'Three', 'Four', 'Five'].map(title => finished(title)));
    const row = rowFor(entry);

    expect(row.contentList).toBe('One, Two, Three, and 2 more');
    expect(rowFor(entry, 'ada', 'fr-FR').contentList).toBe('One, Two, Three et 2 autres');
    expect(row.contents.map(content => content.title)).toEqual(['One', 'Two', 'Three']);
    expect(row.moreCount).toBe(2);
  });
});

describe('activityFeedQuery', () => {
  it('loads the pages by their cursors, and keeps the first of an entry that comes twice', async () => {
    const [first, second, third] = ['first', 'second', 'third'].map(id => entryOf([], id));
    if (!first || !second || !third) {
      throw new Error('three IDs make three entries');
    }
    // It moved up between both pages
    const secondAgain: FeedEntry = {...second, contents: [finished('Example Movie')]};
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    const pages = new Map<string, FeedPage>([
      ['', {entries: [first, second], next_after: 'cursor'}],
      ['cursor', {entries: [secondAgain, third], next_after: null}],
    ]);
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
    vi.stubGlobal('fetch', (request: Request) => {
      const after = new URL(request.url).searchParams.get('after') ?? '';
      return Promise.resolve(Response.json(pages.get(after)));
    });
    const observer = new InfiniteQueryObserver(createQueryClient(), activityFeedQuery);
    const unsubscribe = observer.subscribe(() => undefined);

    await vi.waitFor(() => {
      expect(observer.getCurrentResult().data).toEqual([first, second]);
    });
    await observer.fetchNextPage();

    expect(observer.getCurrentResult().data).toEqual([first, second, third]);
    expect(observer.getCurrentResult().hasNextPage).toBe(false);
    unsubscribe();
  });
});
