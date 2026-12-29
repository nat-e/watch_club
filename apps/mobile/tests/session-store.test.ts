import {QueryClient} from '@tanstack/react-query';
import {
  type CurrentUser,
  getInstance,
  getInstanceOptions,
  hasCode,
  type Instance,
  sendBookToKindle,
  UnexpectedError,
} from '@watchclub/api';
import {currentUserQuery} from '@watchclub/core/accounts/current-user';
import {myRequestsQuery} from '@watchclub/core/requests/requests';
import * as secureStore from 'expo-secure-store';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {SessionStore} from '@/session-store';

const {storage, bundle} = vi.hoisted(() => {
  const bundle: {origin: string | null} = {origin: null};
  return {storage: new Map<string, string>(), bundle};
});

vi.mock('expo-secure-store', () => ({
  getItemAsync: (key: string) => Promise.resolve(storage.get(key) ?? null),
  setItemAsync: (key: string, value: string) => {
    storage.set(key, value);
    return Promise.resolve();
  },
  deleteItemAsync: (key: string) => {
    storage.delete(key);
    return Promise.resolve();
  },
}));

vi.mock('expo/internal/bundle-origin', () => ({getBundleOrigin: () => bundle.origin}));

const INSTANCE = 'https://watchclub.example.com';
const OTHER_INSTANCE = 'https://other.example.com';
const DEV_SERVER = 'http://192.168.1.10:34767';

// biome-ignore-start lint/style/useNamingConvention: the API uses snake_case field names
const ALICE: CurrentUser = {
  id: '0190c0de-0000-7000-8000-000000000001',
  profile_picture_id: null,
  is_instance_administrator: false,
  preferences: {
    locale: 'en-US',
    audio_language: 'original',
    subtitle_language: 'en',
    languages_without_subtitles: ['en'],
    prefers_sdh: false,
  },
  username: 'alice',
};
// biome-ignore-end lint/style/useNamingConvention: the API uses snake_case field names

// biome-ignore-start lint/style/useNamingConvention: the API uses snake_case field names
const KFLIX: Instance = {
  name: 'Kflix',
  version: '0.1.0',
  needs_setup: false,
  web_sentry_dsn: null,
  mobile_sentry_dsn: null,
  sentry_environment: 'production',
};
// biome-ignore-end lint/style/useNamingConvention: the API uses snake_case field names

const OTHER_NAME = 'Movie Night';

/** The token of an App Sign-In Link that works, and signs Bob in. */
const LINK_TOKEN = 'link-token';

const BOB: CurrentUser = {
  ...ALICE,
  id: '0190c0de-0000-7000-8000-000000000002',
  username: 'bob',
};

/** A request the API received: its URL and the session token it sent, if any. */
interface Received {
  url: string;
  token?: string;
}

/**
 * Answers the API as an Instance would, with a new token on each sign-in, and returns the requests
 * it receives. Once `down`, it doesn't answer.
 */
function fakeApi({down = false, password = 'passw0rd'} = {}): Received[] {
  const received: Received[] = [];
  let tokens = 0;
  vi.stubGlobal('fetch', async (request: Request) => {
    const url = new URL(request.url);
    const authorization = request.headers.get('Authorization');
    received.push({
      url: `${url.origin}${url.pathname}`,
      token: authorization?.slice('Bearer '.length),
    });
    if (down) {
      throw new TypeError('Failed to fetch');
    }
    switch (url.pathname) {
      case '/api/auth/login/token': {
        const body: unknown = await request.json();
        if (
          typeof body !== 'object' ||
          body === null ||
          !('password' in body) ||
          body.password !== password
        ) {
          return Response.json({code: 'wrong_credentials', message: 'Wrong'}, {status: 422});
        }
        tokens += 1;
        return Response.json({token: `token-${tokens}`, user: ALICE});
      }
      case '/api/app-sign-in': {
        const body: unknown = await request.json();
        if (
          typeof body !== 'object' ||
          body === null ||
          !('token' in body) ||
          body.token !== LINK_TOKEN
        ) {
          return Response.json({code: 'link_no_longer_works', message: 'Used'}, {status: 422});
        }
        tokens += 1;
        return Response.json({token: `token-${tokens}`, user: BOB}, {status: 201});
      }
      case '/api/auth/logout':
        return new Response(null, {status: 204});
      case '/api/instance':
        return Response.json(url.origin === OTHER_INSTANCE ? {...KFLIX, name: OTHER_NAME} : KFLIX);
      default:
        return Response.json({code: 'not_found', message: 'Not found'}, {status: 404});
    }
  });
  return received;
}

/** Returns a store restored as when the app starts, with the device's secure storage. */
async function startApp(queryClient = new QueryClient()): Promise<SessionStore> {
  const store = new SessionStore(queryClient);
  await store.restore();
  return store;
}

/** Returns a store signed in to the Instance as Alice. */
async function signedIn(queryClient = new QueryClient()): Promise<SessionStore> {
  const store = await startApp(queryClient);
  await store.signIn(INSTANCE, {username: 'alice', password: 'passw0rd'});
  return store;
}

afterEach(() => {
  storage.clear();
  bundle.origin = null;
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe('SessionStore', () => {
  it('starts without an Instance', async () => {
    fakeApi();
    const store = await startApp();
    expect(store.getSession()).toEqual({instanceUrl: null, token: null});
  });

  it('keeps the User signed in to the Instance when the app starts again', async () => {
    const received = fakeApi();
    await signedIn();

    const store = await startApp();
    expect(store.getSession()).toEqual({instanceUrl: INSTANCE, token: 'token-1'});
    await store.signOut();
    expect(received.at(-1)).toEqual({url: `${INSTANCE}/api/auth/logout`, token: 'token-1'});
  });

  it('caches the User and the Instance before it has the token, so the app needs not ask for them', async () => {
    fakeApi();
    const queryClient = new QueryClient();
    const store = await startApp(queryClient);
    const cachedWhenSignedIn: unknown[] = [];
    store.subscribe(() => {
      const token = store.getSession()?.token ?? null;
      if (token !== null) {
        cachedWhenSignedIn.push(
          queryClient.getQueryData(currentUserQuery.queryKey),
          queryClient.getQueryData(getInstanceOptions().queryKey),
        );
      }
    });

    await store.signIn(INSTANCE, {username: 'alice', password: 'passw0rd'});

    expect(cachedWhenSignedIn).toEqual([ALICE, KFLIX]);
  });

  it('keeps neither the Instance nor a token when the credentials are wrong', async () => {
    const received = fakeApi();
    const store = await startApp();

    await expect(
      store.signIn(INSTANCE, {username: 'alice', password: 'wrong'}),
    ).rejects.toMatchObject({code: 'wrong_credentials'});
    expect(received.at(-1)?.url).toBe(`${INSTANCE}/api/auth/login/token`);
    expect(store.getSession()).toEqual({instanceUrl: null, token: null});
  });

  it('signs out on the device even when the server is down, and keeps the Instance', async () => {
    fakeApi();
    const queryClient = new QueryClient();
    const store = await signedIn(queryClient);
    fakeApi({down: true});

    await store.signOut();

    expect(store.getSession()).toEqual({instanceUrl: INSTANCE, token: null});
    expect(queryClient.getQueryData(currentUserQuery.queryKey)).toBeNull();
    expect((await startApp()).getSession()).toEqual({instanceUrl: INSTANCE, token: null});
  });

  it('forgets the token once the API refuses it', async () => {
    fakeApi();
    const store = await signedIn();

    await store.forgetToken();

    expect(store.getSession()).toEqual({instanceUrl: INSTANCE, token: null});
    expect((await startApp()).getSession()).toEqual({instanceUrl: INSTANCE, token: null});
  });

  it("forgets the last Instance's token on signing in to another one", async () => {
    const received = fakeApi();
    const store = await signedIn();

    await store.signIn(OTHER_INSTANCE, {username: 'alice', password: 'passw0rd'});
    await store.signOut();

    expect(received.at(-1)).toEqual({url: `${OTHER_INSTANCE}/api/auth/logout`, token: 'token-2'});
    bundle.origin = INSTANCE;
    expect((await startApp()).getSession()).toEqual({instanceUrl: INSTANCE, token: null});
  });

  it('shows nothing from the last Instance after signing out and in to another one', async () => {
    fakeApi();
    const queryClient = new QueryClient();
    const store = await signedIn(queryClient);
    // biome-ignore lint/style/useNamingConvention: the API uses snake_case field names
    queryClient.setQueryData(myRequestsQuery.queryKey, {on_the_way: [], ready: []});

    await store.signOut();
    await store.signIn(OTHER_INSTANCE, {username: 'alice', password: 'passw0rd'});

    const cachedKeys = queryClient
      .getQueryCache()
      .getAll()
      .map(query => query.queryKey);
    expect(cachedKeys).toEqual([currentUserQuery.queryKey, getInstanceOptions().queryKey]);
    expect(queryClient.getQueryData(getInstanceOptions().queryKey)?.name).toBe(OTHER_NAME);
  });

  it("doesn't take the last Instance's late answer for the one signed in to", async () => {
    fakeApi();
    const queryClient = new QueryClient();
    const store = await signedIn(queryClient);
    await store.signOut();
    // Asked while the session ended, and still without an answer when the User signs in
    const lateAnswer = Promise.withResolvers<Instance>();
    void queryClient.prefetchQuery({...getInstanceOptions(), queryFn: () => lateAnswer.promise});

    const signIn = store.signIn(OTHER_INSTANCE, {username: 'alice', password: 'passw0rd'});
    // Before awaiting the sign-in, which would hang if it waited for the last Instance's answer
    await vi.waitFor(() => {
      expect(queryClient.getQueryData(getInstanceOptions().queryKey)?.name).toBe(OTHER_NAME);
    });
    await signIn;

    lateAnswer.resolve(KFLIX);
    // Runs once everything waiting for the late answer has: the request itself may never settle
    await new Promise(resolve => setImmediate(resolve));
    expect(queryClient.getQueryData(getInstanceOptions().queryKey)?.name).toBe(OTHER_NAME);
  });

  it("forgets the last Instance's name when the other one doesn't give its own", async () => {
    fakeApi();
    const queryClient = new QueryClient();
    const store = await signedIn(queryClient);
    // The Instance refused the token, so the app didn't sign out itself
    await store.forgetToken();
    const answer = globalThis.fetch;
    vi.stubGlobal('fetch', (request: Request) =>
      request.url === `${OTHER_INSTANCE}/api/instance`
        ? Promise.reject(new TypeError('Failed to fetch'))
        : answer(request),
    );

    await store.signIn(OTHER_INSTANCE, {username: 'alice', password: 'passw0rd'});

    expect(queryClient.getQueryData(getInstanceOptions().queryKey)).toBeUndefined();
  });

  it("never sends an Instance's token to the dev server", async () => {
    fakeApi();
    await signedIn();
    bundle.origin = DEV_SERVER;

    const store = await startApp();

    expect(store.getSession()).toEqual({instanceUrl: DEV_SERVER, token: null});
  });

  it('signs in with a link, and keeps the User signed in when the app starts again', async () => {
    fakeApi();
    const queryClient = new QueryClient();
    const store = await startApp(queryClient);

    await expect(store.signInWithLink(INSTANCE, LINK_TOKEN)).resolves.toBe('signedIn');

    expect(store.getSession()).toEqual({instanceUrl: INSTANCE, token: 'token-1'});
    expect(queryClient.getQueryData(currentUserQuery.queryKey)).toEqual(BOB);
    expect((await startApp()).getSession()).toEqual({instanceUrl: INSTANCE, token: 'token-1'});
  });

  it('ends the session that a link replaces, on its own Instance', async () => {
    const received = fakeApi();
    const store = await signedIn();

    await store.signInWithLink(OTHER_INSTANCE, LINK_TOKEN);

    expect(store.getSession()).toEqual({instanceUrl: OTHER_INSTANCE, token: 'token-2'});
    const signOuts = received.filter(({url}) => url.endsWith('/api/auth/logout'));
    expect(signOuts).toEqual([{url: `${INSTANCE}/api/auth/logout`, token: 'token-1'}]);
    bundle.origin = INSTANCE;
    expect((await startApp()).getSession()).toEqual({instanceUrl: INSTANCE, token: null});
  });

  it('closes the last session before the new one, so that its screens close too', async () => {
    fakeApi();
    const store = await signedIn();
    const sessions: unknown[] = [];
    store.subscribe(() => {
      sessions.push(store.getSession());
    });

    await store.signInWithLink(INSTANCE, LINK_TOKEN);

    expect(sessions).toEqual([
      {instanceUrl: INSTANCE, token: null},
      {instanceUrl: INSTANCE, token: 'token-2'},
    ]);
  });

  it("doesn't wait for the last Instance to end the session that a link replaces", async () => {
    fakeApi();
    const store = await signedIn();
    const answer = globalThis.fetch;
    vi.stubGlobal('fetch', (request: Request) =>
      request.url.startsWith(INSTANCE)
        ? Promise.withResolvers<Response>().promise
        : answer(request),
    );

    await store.signInWithLink(OTHER_INSTANCE, LINK_TOKEN);

    expect(store.getSession()).toEqual({instanceUrl: OTHER_INSTANCE, token: 'token-2'});
  });

  it('keeps the current session when the link no longer works', async () => {
    const received = fakeApi();
    const store = await signedIn();

    await expect(store.signInWithLink(OTHER_INSTANCE, 'used')).resolves.toBe('linkNoLongerWorks');

    expect(store.getSession()).toEqual({instanceUrl: INSTANCE, token: 'token-1'});
    // Without the current session's token, which is another Instance's
    expect(received.at(-1)).toEqual({url: `${OTHER_INSTANCE}/api/app-sign-in`, token: undefined});
  });

  it("doesn't take the refusal of a link's Instance for the end of the current session", async () => {
    fakeApi();
    const store = await signedIn();
    vi.stubGlobal('fetch', () =>
      Promise.resolve(Response.json({code: 'unauthorized', message: 'Signed out'}, {status: 401})),
    );

    const error = await store
      .signInWithLink(OTHER_INSTANCE, LINK_TOKEN)
      .catch((caught: unknown) => caught);

    expect(error).toBeInstanceOf(UnexpectedError);
    // The query client signs the User out for any error with this code
    expect(hasCode(error, 'unauthorized')).toBe(false);
    expect(store.getSession()).toEqual({instanceUrl: INSTANCE, token: 'token-1'});
  });

  it("signs in even when the device can't delete the last Instance's token", async () => {
    fakeApi();
    const store = await signedIn();
    vi.spyOn(secureStore, 'deleteItemAsync').mockRejectedValueOnce(new Error('the storage failed'));

    await store.signInWithLink(OTHER_INSTANCE, LINK_TOKEN);

    expect(store.getSession()).toEqual({instanceUrl: OTHER_INSTANCE, token: 'token-2'});
    expect((await startApp()).getSession()).toEqual({
      instanceUrl: OTHER_INSTANCE,
      token: 'token-2',
    });
  });

  it('tells its listeners about each change until they unsubscribe', async () => {
    fakeApi();
    const store = await signedIn();
    const listener = vi.fn();
    const unsubscribe = store.subscribe(listener);

    await store.forgetToken();
    unsubscribe();
    await store.signIn(INSTANCE, {username: 'alice', password: 'passw0rd'});

    expect(listener).toHaveBeenCalledOnce();
  });
});

describe('the time limit of a request', () => {
  // The limits that ran, by their length in milliseconds, for a test to end one
  let limits: Map<number, AbortController>;

  beforeEach(async () => {
    fakeApi();
    await signedIn();

    limits = new Map();
    vi.spyOn(AbortSignal, 'timeout').mockImplementation(limitMs => {
      const limit = new AbortController();
      limits.set(limitMs, limit);
      return limit.signal;
    });
    // Never answers, and fails once the request is canceled
    vi.stubGlobal(
      'fetch',
      ({signal}: Request) =>
        new Promise((_resolve, reject) => {
          signal.addEventListener('abort', () => {
            reject(signal.reason);
          });
        }),
    );
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it('gives up after 15 seconds', async () => {
    const answer = getInstance();
    await vi.waitFor(() => {
      expect([...limits.keys()]).toEqual([15_000]);
    });

    limits.get(15_000)?.abort(new Error('too long'));

    expect((await answer).error).toMatchObject({cause: new Error('too long')});
  });

  it("waits for the request's own limit instead", async () => {
    const answer = sendBookToKindle({
      path: {id: 'kindle'},
      // biome-ignore lint/style/useNamingConvention: the API uses snake_case field names
      body: {media_file_id: 'epub'},
      meta: {timeoutMs: 60_000},
    });
    await vi.waitFor(() => {
      expect([...limits.keys()]).toEqual([60_000]);
    });

    limits.get(60_000)?.abort(new Error('too long'));

    expect((await answer).error).toMatchObject({cause: new Error('too long')});
  });

  it('still lets the caller cancel', async () => {
    const caller = new AbortController();
    const answer = getInstance({signal: caller.signal});
    await vi.waitFor(() => {
      expect(limits.size).toBe(1);
    });

    caller.abort(new Error('not needed any more'));

    expect((await answer).error).toMatchObject({cause: new Error('not needed any more')});
  });
});
