/**
 * The stream of changes: the API tells the app what changed for the signed-in User, and the app
 * reloads only the queries that show it, instead of asking again and again.
 */
import type {QueryClient, QueryKey} from '@tanstack/react-query';
import type {Change} from '@watchclub/api';
import {EventSource, type FetchLike} from 'eventsource';
import {activityFeedQuery} from './activity-feed/activity-feed';
import {forYouQuery} from './home/for-you';
import {keepConnected} from './keep-connected';
import {playbackSessionQuery} from './playback-sessions/playback-session';
import {watchingNowQuery} from './playback-sessions/watching-now';
import {queryKeysShowingAvailability, queryKeysShowingEveryAvailability} from './requests/requests';
import {queryKeysShowingWatchProgress} from './watch-progress/watch-progress';

/** The stream's path on the Instance */
const CHANGES_PATH = '/api/changes';

/**
 * Follows the stream of changes, and reloads what each one names. Returns the function that stops
 * it, which the app calls when the User signs out or leaves it.
 *
 * It opens the stream again on its own when it fails or falls silent, and reloads every query each
 * time it opens: the app may have missed changes while it was closed. `fetch` is the app's, which
 * signs the request in: the browser's cookie, or the mobile app's token.
 */
export function listenToChanges(
  queryClient: QueryClient,
  baseUrl: string,
  fetch: FetchLike,
): () => void {
  return keepConnected(({onHeard, onLost}) => {
    const stream = new EventSource(`${baseUrl}${CHANGES_PATH}`, {fetch});
    stream.addEventListener('open', () => {
      onHeard();
      // Whatever the app missed while the stream was closed: only what's on screen reloads
      reloadQueries(queryClient, []);
    });
    stream.addEventListener('message', event => {
      onHeard();
      reloadQueriesShowingChange(queryClient, String(event.data));
    });
    // The API's sign that the stream is alive, at once then every 15 seconds
    stream.addEventListener('ping', onHeard);
    stream.addEventListener('error', onLost);
    return () => {
      stream.close();
    };
  });
}

/** Reloads the queries that show the change the API sent. */
function reloadQueriesShowingChange(queryClient: QueryClient, changeJson: string): void {
  // biome-ignore lint/nursery/noUnsafeTypeAssertion: the API sends the changes its OpenAPI document describes
  const change = JSON.parse(changeJson) as Change;
  for (const queryKey of queryKeysShowingChange(change)) {
    reloadQueries(queryClient, queryKey);
  }
}

/** Reloads the queries whose key starts with this one, even those whose first answer is on its way. */
function reloadQueries(queryClient: QueryClient, queryKey: QueryKey): void {
  // First, as reloading a query that failed starts a new first answer, which isn't outdated
  reloadAfterFirstAnswer(queryClient, queryKey);
  void queryClient.invalidateQueries({queryKey});
}

/** The first answers on their way that a query reloads after: once, however many changes come meanwhile */
const OUTDATED_FIRST_ANSWERS = new WeakSet<Promise<unknown>>();

/**
 * Reloads the queries whose first answer is on its way, once they have it: it can be older than the
 * change, and TanStack Query doesn't ask again for a query without data.
 */
function reloadAfterFirstAnswer(queryClient: QueryClient, queryKey: QueryKey): void {
  const loadingQueries = queryClient.getQueryCache().findAll({
    queryKey,
    fetchStatus: 'fetching',
    predicate: query => query.state.data === undefined,
  });
  for (const {promise: firstAnswer, queryKey: loadingKey} of loadingQueries) {
    if (firstAnswer === undefined || OUTDATED_FIRST_ANSWERS.has(firstAnswer)) {
      continue;
    }
    OUTDATED_FIRST_ANSWERS.add(firstAnswer);
    firstAnswer.then(
      () => {
        void queryClient.invalidateQueries({queryKey: loadingKey, exact: true});
      },
      // It shows its error, and asks again as the User does
      () => undefined,
    );
  }
}

/** Returns the queries a change reloads, which each domain of the app names. */
function queryKeysShowingChange(change: Change): QueryKey[] {
  switch (change.kind) {
    case 'availability':
      return [...queryKeysShowingAvailability(change.content_id), forYouQuery.queryKey];
    case 'every_availability':
      return [...queryKeysShowingEveryAvailability(), forYouQuery.queryKey];
    case 'watch_progress':
      return queryKeysShowingWatchProgress(change.content_id);
    case 'playback_session':
      return [playbackSessionQuery.queryKey];
    case 'watching_now':
      return [watchingNowQuery.queryKey];
    case 'activity_feed':
      return [activityFeedQuery.queryKey];
  }
  // A kind this version of the app doesn't know yet
  return [];
}
