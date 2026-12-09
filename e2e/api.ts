/**
 * The test stack's API, which tests use to set up or put back what they don't test, signed in as
 * the Instance Administrator.
 */
import {WORKTREE} from './worktree.ts';

/** The Instance Administrator, whom the dev seed creates. */
export const ADMIN = {username: 'admin', password: 'passw0rd'};

/** A language of WatchClub's interface, as the API names it. */
type Locale = 'en-US' | 'fr-FR';

/** Sets the Instance Administrator's language. */
export async function setAdminLocale(locale: Locale): Promise<void> {
  const session = await (await call('POST', '/api/auth/login/token', ADMIN)).json();
  if (!hasProperty(session, 'token') || typeof session.token !== 'string') {
    throw new Error('the API answered the sign-in without a session token');
  }
  const user = await (await call('GET', '/api/me', undefined, session.token)).json();
  if (
    !hasProperty(user, 'preferences') ||
    typeof user.preferences !== 'object' ||
    user.preferences === null
  ) {
    throw new Error("the API answered without the User's preferences");
  }
  await call('PUT', '/api/me/preferences', {...user.preferences, locale}, session.token);
}

/** Calls the API, and returns its answer, or throws when it fails. */
async function call(
  method: string,
  path: string,
  body?: object,
  token?: string,
): Promise<Response> {
  const headers = new Headers({'Content-Type': 'application/json'});
  if (token !== undefined) {
    headers.set('Authorization', `Bearer ${token}`);
  }
  const response = await fetch(new URL(path, WORKTREE.apiUrl), {
    method,
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (!response.ok) {
    throw new Error(`${method} ${path} answered ${response.status}: ${await response.text()}`);
  }
  return response;
}

/** Whether the value is an object with the property. */
function hasProperty<Key extends string>(value: unknown, key: Key): value is Record<Key, unknown> {
  return typeof value === 'object' && value !== null && key in value;
}
