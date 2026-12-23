/**
 * The stream of changes: the API tells the app what changed for the signed-in User, and the app
 * reloads only the queries that show it, instead of asking again and again.
 */
import type {QueryClient, QueryKey} from '@tanstack/react-query';
import type {Change} from '@watchclub/api';
import {EventSource, type FetchLike} from 'eventsource';
import {queryKeysShowingPlaybackSession} from './playback-sessions/playback-session';
import {queryKeysShowingAvailability} from './requests/requests';
import {queryKeysShowingWatchProgress} from './watch-progress/watch-progress';

/** The stream's path on the Instance */
const CHANGES_PATH = '/api/changes';

/**
 * How long the app waits without a change or the stream's ping before it opens the stream again.
 * Twice the 15 seconds between two pings, so one lost ping doesn't reopen it.
 */
const SILENCE_TIMEOUT_MS = 30_000;

/** How long the app waits before opening the stream again, after each failure in a row */
const RETRY_DELAYS_MS = [1_000, 2_000, 5_000, 15_000, 30_000];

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
  let stream: EventSource | null = null;
  let silenceTimer: ReturnType<typeof setTimeout> | undefined;
  let retryTimer: ReturnType<typeof setTimeout> | undefined;
  let consecutiveFailures = 0;
  let isStopped = false;

  /** Opens the stream again later, longer after each failure in a row. */
  function reopenStreamLater() {
    closeStream();
    const delay = RETRY_DELAYS_MS[Math.min(consecutiveFailures, RETRY_DELAYS_MS.length - 1)];
    consecutiveFailures += 1;
    retryTimer = setTimeout(openStream, delay);
  }

  /** Reopens the stream once it has been silent for too long, as a lost connection is. */
  function restartSilenceTimer() {
    clearTimeout(silenceTimer);
    silenceTimer = setTimeout(reopenStreamLater, SILENCE_TIMEOUT_MS);
  }

  /** Closes the stream and forgets what it was waiting for. */
  function closeStream() {
    clearTimeout(silenceTimer);
    clearTimeout(retryTimer);
    stream?.close();
    stream = null;
  }

  /** Opens the stream, and reloads what the app shows as it reads from it. */
  function openStream() {
    if (isStopped) {
      return;
    }

    stream = new EventSource(`${baseUrl}${CHANGES_PATH}`, {fetch});
    // From the attempt on, so that an Instance that takes the request without answering it is
    // given up on as a silent stream is
    restartSilenceTimer();

    stream.addEventListener('open', () => {
      consecutiveFailures = 0;
      // Whatever the app missed while the stream was closed: only what's on screen reloads
      void queryClient.invalidateQueries();
      restartSilenceTimer();
    });
    stream.addEventListener('message', event => {
      restartSilenceTimer();
      reloadQueriesShowingChange(queryClient, String(event.data));
    });
    // The API's sign that the stream is alive, every 15 seconds
    stream.addEventListener('ping', () => {
      restartSilenceTimer();
    });
    stream.addEventListener('error', () => {
      reopenStreamLater();
    });
  }

  openStream();

  return () => {
    isStopped = true;
    closeStream();
  };
}

/** Reloads the queries that show the change the API sent. */
function reloadQueriesShowingChange(queryClient: QueryClient, changeJson: string): void {
  // biome-ignore lint/nursery/noUnsafeTypeAssertion: the API sends the changes its OpenAPI document describes
  const change = JSON.parse(changeJson) as Change;
  for (const queryKey of queryKeysShowingChange(change)) {
    void queryClient.invalidateQueries({queryKey});
  }
}

/** Returns the queries a change reloads, which each domain of the app names. */
function queryKeysShowingChange(change: Change): QueryKey[] {
  switch (change.kind) {
    case 'availability':
      return queryKeysShowingAvailability(change.content_id);
    case 'watch_progress':
      return queryKeysShowingWatchProgress(change.content_id);
    case 'playback_session':
      return queryKeysShowingPlaybackSession();
  }
  // A kind this version of the app doesn't know yet
  return [];
}
