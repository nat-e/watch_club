/**
 * The stream of changes: the API tells the app what changed for the signed-in User, and the app
 * reloads only the queries that show it, instead of asking again and again.
 */
import type {QueryClient, QueryKey} from '@tanstack/react-query';
import type {Change} from '@watchclub/api';
import {EventSource, type FetchLike} from 'eventsource';
import {availabilityChangeKeys} from './requests/requests';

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
  let failures = 0;
  let isStopped = false;

  /** Opens the stream again later, longer after each failure in a row. */
  function reopenLater() {
    close();
    const delay = RETRY_DELAYS_MS[Math.min(failures, RETRY_DELAYS_MS.length - 1)];
    failures += 1;
    retryTimer = setTimeout(open, delay);
  }

  /** Reopens the stream once it has been silent for too long, as a lost connection is. */
  function awaitNextEvent() {
    clearTimeout(silenceTimer);
    silenceTimer = setTimeout(reopenLater, SILENCE_TIMEOUT_MS);
  }

  /** Closes the stream and forgets what it was waiting for. */
  function close() {
    clearTimeout(silenceTimer);
    clearTimeout(retryTimer);
    stream?.close();
    stream = null;
  }

  /** Opens the stream, and reloads what the app shows as it reads from it. */
  function open() {
    if (isStopped) {
      return;
    }

    stream = new EventSource(`${baseUrl}${CHANGES_PATH}`, {fetch});
    // From the attempt on, so that an Instance that takes the request without answering it is
    // given up on as a silent stream is
    awaitNextEvent();

    stream.addEventListener('open', () => {
      failures = 0;
      // Whatever the app missed while the stream was closed: only what's on screen reloads
      void queryClient.invalidateQueries();
      awaitNextEvent();
    });
    stream.addEventListener('message', event => {
      awaitNextEvent();
      reloadChanged(queryClient, String(event.data));
    });
    // The API's sign that the stream is alive, every 15 seconds
    stream.addEventListener('ping', () => {
      awaitNextEvent();
    });
    stream.addEventListener('error', () => {
      reopenLater();
    });
  }

  open();

  return () => {
    isStopped = true;
    close();
  };
}

/** Reloads the queries that show the change the API sent. */
function reloadChanged(queryClient: QueryClient, data: string): void {
  // biome-ignore lint/nursery/noUnsafeTypeAssertion: the API sends the changes its OpenAPI document describes
  const change = JSON.parse(data) as Change;
  for (const queryKey of keysToReload(change)) {
    void queryClient.invalidateQueries({queryKey});
  }
}

/** Returns the queries a change reloads, which each domain of the app names. */
function keysToReload(change: Change): QueryKey[] {
  switch (change.kind) {
    case 'availability':
      return availabilityChangeKeys(change.content_id);
  }
  // A kind this version of the app doesn't know yet
  return [];
}
