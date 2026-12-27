import type {QueryClient} from '@tanstack/react-query';
import {
  type ContentType,
  client,
  type NextMedia,
  type PlayState,
  type Screen,
} from '@watchclub/api';
import openApiDocument from '@watchclub/api/openapi.json' with {type: 'json'};
import {afterEach, describe, expect, it, vi} from 'vitest';
import {
  buildLibraryOffer,
  MAX_CONTENTS_PER_CALL,
  type PlayableContent,
  playStateQuery,
} from '../../src/contents/play-state';
import {createI18n} from '../../src/l10n';
import {createQueryClient} from '../../src/query-client';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

const REQUESTABLE: PlayState = {
  availability: {kind: 'requestable'},
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  watch_progress: {status: 'not_started', next_media: null, percent: null, can_mark_watched: true},
};

/** The Contents of each call the API answered, so a test sees how they were bundled. */
interface AnsweredCalls {
  contentIds: string[][];
}

/**
 * Answers every call about Contents with their play state, and keeps the ids each call asked
 * about.
 */
function answerPlayStates(playState: PlayState = REQUESTABLE): AnsweredCalls {
  const calls: AnsweredCalls = {contentIds: []};
  vi.stubGlobal('fetch', (request: Request) => {
    const contentIds = new URL(request.url).searchParams.getAll('content_ids');
    calls.contentIds.push(contentIds);
    const answer = Object.fromEntries(contentIds.map(contentId => [contentId, playState]));
    return Promise.resolve(Response.json(answer));
  });
  return calls;
}

/** Reads each Content's play state, as the buttons of one screen do while it renders. */
function readPlayStates(queryClient: QueryClient, contentIds: string[]) {
  return Promise.all(contentIds.map(id => queryClient.fetchQuery(playStateQuery(id))));
}

/** Returns the ids of `count` Contents, such as `content-1` */
function contentIds(count: number): string[] {
  return Array.from({length: count}, (_, index) => `content-${index + 1}`);
}

/** Returns the most Contents one call may ask about, as the API's document gives it. */
function maxContentsPerCall(): number {
  const {parameters} = openApiDocument.paths['/api/contents/play-state'].get;
  const askedIds = parameters.find(parameter => parameter.name === 'content_ids');
  if (askedIds === undefined) {
    throw new Error('the API no longer takes content_ids');
  }
  return askedIds.schema.maxItems;
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('playStateQuery', () => {
  it('asks the API about the Contents of the same tick in one call', async () => {
    const calls = answerPlayStates();
    const queryClient = createQueryClient();

    const playStates = await readPlayStates(queryClient, ['comet', 'adrift', 'sandglass']);

    expect(playStates).toEqual([REQUESTABLE, REQUESTABLE, REQUESTABLE]);
    expect(calls.contentIds).toEqual([['comet', 'adrift', 'sandglass']]);
  });

  it('splits a burst into calls the API accepts', async () => {
    const calls = answerPlayStates();
    const queryClient = createQueryClient();

    await readPlayStates(queryClient, contentIds(120));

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

    const playStates = readPlayStates(queryClient, ['comet', 'adrift']);

    await expect(playStates).rejects.toThrow('Unknown Content');
  });

  it('fails the Contents the API left out of its answer', async () => {
    vi.stubGlobal('fetch', () => Promise.resolve(Response.json({comet: REQUESTABLE})));
    const queryClient = createQueryClient();

    await expect(queryClient.fetchQuery(playStateQuery('comet'))).resolves.toEqual(REQUESTABLE);
    await expect(queryClient.fetchQuery(playStateQuery('adrift'))).rejects.toThrow(
      'The API answered about other Contents',
    );
  });

  it('asks again for each query client, so a batch never crosses a sign-out', async () => {
    const calls = answerPlayStates();
    const signedInUser = createQueryClient();
    const nextUser = createQueryClient();

    await Promise.all([
      readPlayStates(signedInUser, ['comet']),
      readPlayStates(nextUser, ['adrift']),
    ]);

    expect(calls.contentIds).toEqual([['comet'], ['adrift']]);
  });
});

const t = createI18n('en-US').getFixedT('en-US', 'core');

/** Returns the Content Comet, of this type. */
function comet(contentType: ContentType): PlayableContent {
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  return {id: 'comet', title: 'Comet', content_type: contentType};
}

describe('buildLibraryOffer for a Book', () => {
  const ebook: NextMedia = {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    id: 'ebook',
    group_number: null,
    number_in_group: null,
    is_in_library: true,
    can_resume: false,
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  };

  it('downloads the Ebook of a Book in the Library', () => {
    expect(buildLibraryOffer(comet('book'), ebook, /* activeScreen= */ null, t)).toEqual({
      kind: 'download',
      label: 'Download',
      labelWithTitle: 'Download Comet',
      mediaId: 'ebook',
      disabledReason: null,
    });
  });

  it('has nothing to download until the play state loads, and outside the Library', () => {
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    const missingEbook: NextMedia = {...ebook, is_in_library: false};

    expect(
      buildLibraryOffer(comet('book'), /* nextMedia= */ null, /* activeScreen= */ null, t).mediaId,
    ).toBeNull();
    expect(
      buildLibraryOffer(comet('book'), missingEbook, /* activeScreen= */ null, t).mediaId,
    ).toBeNull();
  });
});

describe('buildLibraryOffer for a video', () => {
  /** Returns the fourth Episode of season 1, which the User watches next. */
  function nextEpisode({isInLibrary}: {isInLibrary: boolean}): NextMedia {
    return {
      // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
      id: 'episode-4',
      group_number: 1,
      number_in_group: 4,
      is_in_library: isInLibrary,
      can_resume: false,
      // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
    };
  }

  it("plays a TV Show once the User's next Episode is in the Library", () => {
    const offer = buildLibraryOffer(
      comet('tv_show'),
      nextEpisode({isInLibrary: true}),
      /* activeScreen= */ null,
      t,
    );

    expect(offer).toMatchObject({
      kind: 'play',
      mediaId: 'episode-4',
      label: 'Play S01E04',
      disabledReason: null,
    });
  });

  it('has nothing to play while only other Episodes are in the Library, and says so', () => {
    const offer = buildLibraryOffer(
      comet('tv_show'),
      nextEpisode({isInLibrary: false}),
      /* activeScreen= */ null,
      t,
    );

    expect(offer).toMatchObject({
      kind: 'play',
      mediaId: null,
      disabledReason: expect.stringContaining('S01E04'),
    });
  });

  it('names the Screen that it plays on, when that is another one', () => {
    const iPhone: Screen = {id: 'phone', kind: 'phone', name: 'iPhone'};
    const next = nextEpisode({isInLibrary: true});
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    const started: NextMedia = {...next, can_resume: true};

    expect(buildLibraryOffer(comet('tv_show'), next, iPhone, t)).toMatchObject({
      label: 'Play S01E04 on iPhone',
      labelWithTitle: 'Play S01E04 of Comet on iPhone',
    });
    expect(buildLibraryOffer(comet('tv_show'), started, iPhone, t)).toMatchObject({
      label: 'Resume S01E04 on iPhone',
    });
  });

  it('has nothing to play until the play state loads', () => {
    const offer = buildLibraryOffer(
      comet('movie'),
      /* nextMedia= */ null,
      /* activeScreen= */ null,
      t,
    );

    expect(offer).toMatchObject({mediaId: null, disabledReason: null});
  });
});
