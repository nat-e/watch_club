/**
 * Watching Now on Home: the other Users who are playing something, as both apps show them.
 */
import {queryOptions, useQuery} from '@tanstack/react-query';
import * as api from '@watchclub/api';
import {episodesCode} from '../contents/episode-code';

/**
 * The query of the other Users Watching Now, the last to start first. The changes stream says when
 * it's old.
 */
export const watchingNowQuery = queryOptions({
  queryKey: api.listWatchingNowQueryKey(),
  // The generated one would ask the Instance's address in the key, which the mobile app only sets
  // once this module loaded
  queryFn: async ({signal}) => {
    const {data} = await api.listWatchingNow({signal, throwOnError: true});
    return data;
  },
});

/** A User Watching Now, as their row shows them, beside the title of what they watch. */
export interface WatchingNowRow {
  user: api.UserSummary;
  content: api.WatchingNowContent;
  /** The User's name, and the Episode they watch if any, such as "remy" or "remy · S01E02" */
  details: string;
}

/** Returns the other Users Watching Now: none until they load, or when that fails. */
export function useWatchingNow(): WatchingNowRow[] {
  const {data: users} = useQuery(watchingNowQuery);
  return (users ?? []).map(user => watchingNowRow(user));
}

/** Returns the row of a User Watching Now. */
export function watchingNowRow({user, content, media}: api.UserWatchingNow): WatchingNowRow {
  const episode = episodesCode(media);
  return {
    user,
    content,
    details: episode === null ? user.username : `${user.username} · ${episode}`,
  };
}
