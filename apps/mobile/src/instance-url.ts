/**
 * Finds the Instance at an address, which the User types, such as `watchclub.example.com`, or which an
 * App Sign-In Link gives.
 */
import {getInstance, type Instance} from '@watchclub/api';

/** The characters an address can't have: spaces, `\`, which URLs take for a `/`, a query and a fragment. */
const REFUSED_CHARACTERS = /[\s\\?#]/;

/** The start of an address that says its scheme, unlike `watchclub.example.com:4000`. */
const SCHEME = /^[a-z][a-z\d+.-]*:\/\//i;

/** The reason the app can't use the Instance at an address. */
export type InstanceError = 'invalidAddress' | 'unreachable' | 'needsSetup';

/** An Instance the app can use: its base URL and its Instance Name. */
export interface FoundInstance {
  url: string;
  name: string;
}

/**
 * Returns the base URL of the Instance at the address, such as `watchclub.example.com`, or null when it
 * isn't an address. HTTPS unless it starts with `http://`.
 *
 * It's the URL that requests go to, for the User to see where they sign in: a letter that only looks like
 * another shows as `xn--`. An address with a username, as in `https://club.example.com@evil.example`,
 * isn't one, as it leads to the host after the `@`.
 */
export function instanceUrl(address: string): string | null {
  const trimmed = address.trim();
  if (REFUSED_CHARACTERS.test(trimmed)) {
    return null;
  }
  const url = URL.parse(SCHEME.test(trimmed) ? trimmed : `https://${trimmed}`);
  if (url === null || !['http:', 'https:'].includes(url.protocol)) {
    return null;
  }
  if (url.username !== '' || url.password !== '') {
    return null;
  }
  // A path stays, for Instances behind a reverse proxy that serves several apps
  return `${url.origin}${url.pathname.replace(/\/+$/, '')}`;
}

/**
 * Returns the Instance at the address once a WatchClub that's set up answers there, or the reason the app
 * can't use it.
 */
export async function checkInstance(
  address: string,
): Promise<FoundInstance | {error: InstanceError}> {
  const url = instanceUrl(address);
  if (url === null) {
    return {error: 'invalidAddress'};
  }
  const {data} = await getInstance({baseUrl: url});
  // Nothing when the request fails, and something else when another app answers it
  if (!isInstance(data)) {
    return {error: 'unreachable'};
  }
  return data.needs_setup ? {error: 'needsSetup'} : {url, name: data.name};
}

function isInstance(data: unknown): data is Instance {
  return (
    typeof data === 'object' &&
    data !== null &&
    'name' in data &&
    typeof data.name === 'string' &&
    'version' in data &&
    typeof data.version === 'string' &&
    'needs_setup' in data &&
    typeof data.needs_setup === 'boolean'
  );
}
