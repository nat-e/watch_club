/**
 * The test stack's API, which tests use to set up or put back what they don't test, signed in as
 * the Instance Administrator.
 */
import {ADMIN} from './fixtures.ts';
import {worktree} from './worktree.ts';

/** A language of WatchClub's interface, as the API names it. */
type Locale = 'en-US' | 'fr-FR';

/** Sets the Instance Administrator's language. */
export async function setAdminLocale(locale: Locale): Promise<void> {
  const {token} = await call<{token: string}>('POST', '/api/auth/login/token', ADMIN);
  const {preferences} = await call<{preferences: object}>('GET', '/api/me', undefined, token);
  await call('PUT', '/api/me/preferences', {...preferences, locale}, token);
}

/** Calls the API, and returns the body of its answer, or throws when it fails. */
async function call<Answer>(
  method: string,
  path: string,
  body?: object,
  token?: string,
): Promise<Answer> {
  const headers = new Headers({'Content-Type': 'application/json'});
  if (token !== undefined) {
    headers.set('Authorization', `Bearer ${token}`);
  }
  const response = await fetch(new URL(path, worktree.apiUrl), {
    method,
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (!response.ok) {
    throw new Error(`${method} ${path} answered ${response.status}: ${await response.text()}`);
  }
  return response.json();
}
