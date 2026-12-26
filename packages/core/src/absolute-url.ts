/** The whole URLs of the Instance's files, which are opened without the app's API client. */
import {client} from '@watchclub/api';

/**
 * Returns the whole URL of a file, such as a stream's, from the path the API gives: the mobile app's
 * players, pictures and links only take whole URLs, where the web app's read the server's own path.
 */
export function absoluteUrl(path: string): string {
  const instanceUrl = client.getConfig().baseUrl;
  return instanceUrl === undefined ? path : new URL(path, instanceUrl).toString();
}
