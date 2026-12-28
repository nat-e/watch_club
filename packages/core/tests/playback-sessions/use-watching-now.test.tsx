// @vitest-environment jsdom
import {type QueryClient, QueryClientProvider} from '@tanstack/react-query';
import {type CurrentUser, client, type UserWatchingNow} from '@watchclub/api';
import {act} from 'react';
import {createRoot, type Root} from 'react-dom/client';
import {I18nextProvider} from 'react-i18next';
import {afterEach, beforeEach, expect, it, vi} from 'vitest';
import {currentUserQuery} from '../../src/accounts/current-user';
import {listenToChanges} from '../../src/changes';
import {createI18n} from '../../src/l10n';
import {useWatchingNow} from '../../src/playback-sessions/watching-now';
import {createQueryClient} from '../../src/query-client';

const INSTANCE_URL = 'https://watchclub.example.com';
client.setConfig({baseUrl: INSTANCE_URL});

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case

/** The current User */
const ADA: CurrentUser = {
  id: 'ada',
  username: 'ada',
  profile_picture_id: null,
  is_instance_administrator: false,
  preferences: {
    locale: 'en-US',
    audio_language: 'original',
    subtitle_language: 'en',
    languages_without_subtitles: ['en'],
    prefers_sdh: false,
  },
};

/** Returns the User with this ID, who watches a Movie. */
function watchingMovie(userId: string): UserWatchingNow {
  return {
    user: {id: userId, username: userId, profile_picture_id: null},
    content: {
      id: 'movie',
      content_type: 'movie',
      external_id: '9000005',
      title: 'Example Movie',
      poster: null,
    },
    media: [{group_number: null, number_in_group: null}],
  };
}

// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case

/** The Users Watching Now, as the API answers them */
let usersWatchingNow: UserWatchingNow[];
/** Writes into the stream of changes */
let changes: ReadableStreamDefaultController<Uint8Array>;
/** What the rows on Home say of each User */
let shownDetails: string[];

let queryClient: QueryClient;
let root: Root;
let stopListening: () => void;

function Home() {
  shownDetails = useWatchingNow().map(row => row.details);
  return null;
}

/** Changes who is Watching Now on the server, which tells the app. */
function changeWatchingNow(users: UserWatchingNow[]) {
  usersWatchingNow = users;
  changes.enqueue(new TextEncoder().encode('data: {"kind":"watching_now"}\n\n'));
}

async function waitForDetails(details: string[]) {
  await act(() =>
    vi.waitFor(() => {
      expect(shownDetails).toEqual(details);
    }),
  );
}

beforeEach(async () => {
  usersWatchingNow = [watchingMovie('remy')];
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('fetch', async () => Response.json(usersWatchingNow));
  queryClient = createQueryClient();
  // The API of this test only answers who is Watching Now
  queryClient.setQueryDefaults(currentUserQuery.queryKey, {staleTime: 'static'});
  queryClient.setQueryData(currentUserQuery.queryKey, ADA);
  const stream = new ReadableStream<Uint8Array>({
    start: controller => {
      changes = controller;
    },
  });
  stopListening = listenToChanges(
    queryClient,
    INSTANCE_URL,
    async () => new Response(stream, {headers: {'content-type': 'text/event-stream'}}),
  );
  root = createRoot(document.createElement('div'));
  await act(() => {
    root.render(
      <QueryClientProvider client={queryClient}>
        <I18nextProvider i18n={createI18n('en-US')}>
          <Home />
        </I18nextProvider>
      </QueryClientProvider>,
    );
  });
});

afterEach(async () => {
  stopListening();
  await act(() => {
    root.unmount();
  });
  queryClient.clear();
  vi.unstubAllGlobals();
});

it('shows the current User as they start, until the server says that they left', async () => {
  await waitForDetails(['remy']);

  changeWatchingNow([watchingMovie('ada'), watchingMovie('remy')]);
  await waitForDetails(['You', 'remy']);

  changeWatchingNow([watchingMovie('remy')]);
  await waitForDetails(['remy']);
});
