/**
 * The Session outside React: who's signed in, and to which Instance. The Instance's URL and the
 * session token stay in the device's secure storage, and the API client sends every request with
 * them.
 */
import type {QueryClient} from '@tanstack/react-query';
import {
  type AppSession,
  type Auth,
  type Credentials,
  client,
  getInstanceOptions,
  hasCode,
  loginToken,
  logout,
  signInWithLink,
  UnexpectedError,
} from '@watchclub/api';
import {forgetCurrentUser, setCurrentUser} from '@watchclub/core/accounts/current-user';
import {getBundleOrigin} from 'expo/internal/bundle-origin';
import * as secureStore from 'expo-secure-store';

/** The Instance the app talks to, and the session token it has for it. */
export interface Session {
  /** The base URL of the Instance the User last signed in to, or null before they first do */
  readonly instanceUrl: string | null;
  /**
   * The token of the session on the Instance, which the API client sends and which the Instance
   * may no longer accept, or null when the app has none
   */
  readonly token: string | null;
}

const INSTANCE_URL_KEY = 'instance-url';

/**
 * The time the app waits for the Instance's answer before giving up, as React Native sets none. A
 * request that takes longer has its own `timeoutMs`.
 */
const DEFAULT_TIMEOUT_MS = 15_000;

// Once for the app: the client keeps its interceptors when its settings change
client.interceptors.request.use((request, {meta}) => {
  const timeout = AbortSignal.timeout(meta?.timeoutMs ?? DEFAULT_TIMEOUT_MS);
  // The caller can still cancel it, as TanStack Query does once no screen needs the answer
  return new Request(request, {signal: AbortSignal.any([request.signal, timeout])});
});

/**
 * The store of the device's Session, which keeps it in secure storage and in the API client's
 * settings.
 */
export class SessionStore {
  private session?: Session = undefined;
  private readonly listeners = new Set<() => void>();

  constructor(private readonly queryClient: QueryClient) {}

  /** Returns the Session, or undefined until `restore` ends: a new object after each change. */
  getSession(): Session | undefined {
    return this.session;
  }

  /** Calls the listener after each change of the Session, until the returned function is called. */
  subscribe(listener: () => void): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }

  /**
   * Restores the Session the app had when it last stopped, without what the device can't read. In
   * development, the Instance is the Expo dev server the app loaded from, which forwards the API to
   * the server running beside it.
   */
  async restore(): Promise<void> {
    const instanceUrl = getBundleOrigin() ?? (await readItem(INSTANCE_URL_KEY));
    const token = instanceUrl === null ? null : await readItem(tokenKey(instanceUrl));
    this.update(instanceUrl, token);
  }

  /** Signs in to the Instance with the credentials, and keeps the User signed in on this device. */
  async signIn(instanceUrl: string, credentials: Credentials): Promise<void> {
    const {data} = await loginToken({baseUrl: instanceUrl, body: credentials, throwOnError: true});
    await this.replaceSession(instanceUrl, data);
  }

  /**
   * Signs in to the Instance with the token of an App Sign-In Link, which then stops working, and keeps
   * the User signed in on this device. Returns whether it did: false when the link no longer works.
   */
  async signInWithLink(instanceUrl: string, linkToken: string): Promise<boolean> {
    const {data, error, response} = await signInWithLink({
      baseUrl: instanceUrl,
      body: {token: linkToken},
    });
    if (hasCode(error, 'link_no_longer_works')) {
      return false;
    }
    if (error !== undefined) {
      // Without the API's code: `unauthorized` would sign the User out of the Instance they're on, which
      // may not be the link's
      throw new UnexpectedError({cause: error}, response?.status);
    }
    await this.replaceSession(instanceUrl, data);
    return true;
  }

  /**
   * Keeps the new session on this device, in place of the last one, if any, which ends. The app keeps one
   * token.
   */
  private async replaceSession(instanceUrl: string, {token, user}: AppSession) {
    const last = this.session;
    // The new one first, so that the app stays signed in wherever it stops
    await secureStore.setItemAsync(tokenKey(instanceUrl), token);
    await secureStore.setItemAsync(INSTANCE_URL_KEY, instanceUrl);
    if (last?.instanceUrl && last.instanceUrl !== instanceUrl) {
      // The new session is saved: a token left behind matters less than signing in
      await secureStore.deleteItemAsync(tokenKey(last.instanceUrl)).catch(() => undefined);
    }
    if (last?.instanceUrl && last.token !== null) {
      // In the background, as that Instance may be down, and to it, whatever the client's settings are
      void logout({baseUrl: last.instanceUrl, auth: bearerAuth(last.token)});
      // Signed out in between, so that the screens of the last User close, with what they show
      this.update(instanceUrl, null);
    }

    // The client before the User, as the screens that show the User ask the API again with its
    // token, and the User and the Instance before the listeners, so the app doesn't wait for the
    // API. Tried once, as the app says at once when it can't reach the Instance
    configureClient(instanceUrl, token);
    // Without the answers and requests the last session left, which may be another Instance's: a
    // refused token leaves some, and so does a request sent as the session ended
    await forgetCurrentUser(this.queryClient);
    await setCurrentUser(this.queryClient, user);
    await this.queryClient.prefetchQuery({...getInstanceOptions(), retry: false});
    this.update(instanceUrl, token);
  }

  /** Ends the session, on this device even when the server can't be reached. */
  async signOut(): Promise<void> {
    await logout();
    await this.deleteToken();
    await forgetCurrentUser(this.queryClient);
  }

  /** Forgets the session token once the API refuses it, as when the session ended elsewhere. */
  async forgetToken(): Promise<void> {
    const token = this.session?.token ?? null;
    if (token !== null) {
      await this.deleteToken();
    }
  }

  private async deleteToken() {
    const instanceUrl = this.session?.instanceUrl ?? null;
    if (instanceUrl !== null) {
      await secureStore.deleteItemAsync(tokenKey(instanceUrl));
    }
    this.update(instanceUrl, null);
  }

  /** Sends the API's requests to the Instance with the token, and tells the listeners. */
  private update(instanceUrl: string | null, token: string | null) {
    configureClient(instanceUrl, token);
    this.session = {instanceUrl, token};
    for (const listener of this.listeners) {
      listener();
    }
  }
}

/**
 * Returns the value of the key in secure storage, or null when there's none or the device can't
 * read it, as when Android lost the key that encrypts it. An unreadable value is deleted, so the
 * next start reads the storage cleanly.
 */
async function readItem(key: string): Promise<string | null> {
  try {
    return await secureStore.getItemAsync(key);
  } catch {
    // Starting signed out matters more than cleaning up, which the next start tries again
    await secureStore.deleteItemAsync(key).catch(() => undefined);
    return null;
  }
}

/** Sends the API's requests to the Instance, with the token. */
function configureClient(instanceUrl: string | null, token: string | null) {
  client.setConfig({
    baseUrl: instanceUrl ?? undefined,
    auth: bearerAuth(token),
  });
}

/** Returns the API client's `auth` setting that sends the session token, as the app has no cookie. */
function bearerAuth(token: string | null) {
  return ({scheme}: Auth) => (scheme === 'bearer' ? (token ?? undefined) : undefined);
}

/**
 * Returns the key of the Instance's session token, in the characters secure storage allows. Each
 * Instance has its own key, so a token never goes to another Instance than the one that gave it.
 */
function tokenKey(instanceUrl: string): string {
  const hex = Array.from(new TextEncoder().encode(instanceUrl), byte =>
    byte.toString(16).padStart(2, '0'),
  );
  return `session-token-${hex.join('')}`;
}
