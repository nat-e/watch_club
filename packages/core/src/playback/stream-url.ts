/** The URLs of a Media File's stream, which players load without the app's API client. */
import {client} from '@watchclub/api';

/**
 * Returns the whole URL of a file of a stream, from the path the API gives: the mobile app's players
 * and pictures only take whole URLs, where the web app's read the server's own path.
 */
export function absoluteStreamUrl(path: string): string {
  const instanceUrl = client.getConfig().baseUrl;
  return instanceUrl === undefined ? path : new URL(path, instanceUrl).toString();
}
