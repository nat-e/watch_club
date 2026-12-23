import {useQueryClient, useSuspenseQuery} from '@tanstack/react-query';
import {currentUserQuery} from '@watchclub/core/accounts/current-user';
import {listenToChanges} from '@watchclub/core/changes';
import type {FetchLike} from 'eventsource';
import {useEffect} from 'react';

/** Opens the stream as the page itself would, with the session cookie. */
const fetchWithSession: FetchLike = (url, init) => fetch(url, {...init, credentials: 'include'});

/**
 * Follows the stream of changes while a User is signed in, so that what they see reloads on its own,
 * and stops it once they sign out. The root route calls it, so that every page shares one stream.
 */
export function useChangesStream(): void {
  const queryClient = useQueryClient();
  const {data: user} = useSuspenseQuery(currentUserQuery);
  const userId = user?.id;

  useEffect(() => {
    if (userId === undefined) {
      return;
    }
    return listenToChanges(queryClient, window.location.origin, fetchWithSession);
  }, [userId, queryClient]);
}
