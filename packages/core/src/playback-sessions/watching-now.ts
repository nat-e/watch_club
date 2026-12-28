/**
 * Watching Now on Home: the Users who are playing something, as both apps show them.
 */
import {queryOptions, useQuery} from '@tanstack/react-query';
import * as api from '@watchclub/api';
import type {TFunction} from 'i18next';
import {useTranslation} from 'react-i18next';
import {useCurrentUser} from '../accounts/current-user';
import {episodesCode} from '../contents/episode-code';

/**
 * The query of the Users Watching Now: the current User first, then the others, the last to start
 * first. The changes stream says when it's old.
 */
export const watchingNowQuery = queryOptions(api.listWatchingNowOptions());

/** A User Watching Now, as their row shows them, beside the title of what they watch. */
export interface WatchingNowRow {
  user: api.UserSummary;
  content: api.WatchingNowContent;
  /** Their Username, or "You", and the Episode they watch if any, such as "remy" or "You · S01E02" */
  details: string;
}

/** Returns the Users Watching Now: none until they load, or when that fails. */
export function useWatchingNow(): WatchingNowRow[] {
  const {t} = useTranslation('core');
  const {id: userId} = useCurrentUser();
  const {data: users} = useQuery(watchingNowQuery);
  return (users ?? []).map(user => watchingNowRow(user, userId, t));
}

/**
 * Returns the row of a User Watching Now, as the current User sees it, whose ID is `userId`, in the
 * language that `t` translates into.
 */
export function watchingNowRow(
  {user, content, media}: api.UserWatchingNow,
  userId: api.UserId,
  t: TFunction<'core'>,
): WatchingNowRow {
  const name = user.id === userId ? t($ => $.core.watchProgress.you) : user.username;
  const episode = episodesCode(media);
  return {
    user,
    content,
    details: episode === null ? name : `${name} · ${episode}`,
  };
}
