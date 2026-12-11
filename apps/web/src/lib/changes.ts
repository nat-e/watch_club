import {useQueryClient} from '@tanstack/react-query';
import {listenToChanges} from '@watchclub/core/changes';
import type {FetchLike} from 'eventsource';
import {useEffect} from 'react';

/** Opens the stream as the page itself would, with the session cookie. */
const fetchWithSession: FetchLike = (url, init) => fetch(url, {...init, credentials: 'include'});

/**
 * Follows the stream of changes while the User is on the signed-in pages, so that what they see
 * reloads on its own, and stops it once they leave them or sign out.
 */
export function useChangesStream(): void {
  const queryClient = useQueryClient();
  useEffect(
    () => listenToChanges(queryClient, window.location.origin, fetchWithSession),
    [queryClient],
  );
}
