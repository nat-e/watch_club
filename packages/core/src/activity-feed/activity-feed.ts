/**
 * The Activity Feed on Home: what the Users finished playing lately, as both apps show it.
 */
import {infiniteQueryOptions, useInfiniteQuery} from '@tanstack/react-query';
import * as api from '@watchclub/api';
import type {TFunction} from 'i18next';
import {useTranslation} from 'react-i18next';
import {useCurrentUser} from '../accounts/current-user';
import {episodesCode} from '../contents/episode-code';
import {nameList} from '../conversations/words';
import {formatTimeAgo} from '../l10n';

/** The most Contents an entry names */
const MAX_NAMED_CONTENTS = 4;

/** The cursor that stands for the top of the feed, where the first page starts */
const TOP: string = '';

/**
 * The query of the Activity Feed, the latest entry first, loaded 8 at a time. The changes stream
 * says when it's old. An entry that moved up while a page loaded can come twice: the first stays.
 */
export const activityFeedQuery = infiniteQueryOptions({
  queryKey: api.listActivityFeedInfiniteQueryKey(),
  // The generated one would ask the Instance's address in the key, which the mobile app only sets
  // once this module loaded
  queryFn: async ({pageParam, signal}) => {
    const {data} = await api.listActivityFeed({
      query: {after: pageParam === TOP ? undefined : pageParam},
      signal,
      throwOnError: true,
    });
    return data;
  },
  initialPageParam: TOP,
  getNextPageParam: lastPage => lastPage.next_after,
  select: data => uniqueEntries(data.pages.flatMap(page => page.entries)),
});

/** What a User finished in one go, as a line of the Activity Feed shows it. */
export interface FeedEntryRow {
  id: string;
  user: api.UserSummary;
  /** Whether it's the User's own, which reads "You watched" */
  isYours: boolean;
  /** Such as "Example Movie, Night Shift S01E02, Corner Booth, and 2 more" */
  contentList: string;
  /** The Contents it names, whose posters show: 4 at most */
  contents: api.FeedContent[];
  /** The number of Contents left out, 0 when they all show */
  moreCount: number;
  /** When they finished the last of it, such as "2 hours ago" */
  time: string;
}

/** The Activity Feed, as Home shows it. */
export interface ActivityFeed {
  /** The progress of loading the first page */
  status: 'loading' | 'failed' | 'done';
  /** The entries of the pages loaded so far, the latest first */
  entries: FeedEntryRow[];
  /** Whether more pages are left to load */
  hasMore: boolean;
  isLoadingMore: boolean;
  /** Whether the next page failed to load, until `loadMore` tries again */
  loadMoreFailed: boolean;
  /** Loads the next page, unless one is loading */
  loadMore: () => void;
  /** Loads the first page again, after it failed */
  retry: () => void;
}

/** Returns the Activity Feed, whose next pages load as the User asks for them. */
export function useActivityFeed(): ActivityFeed {
  const {t, i18n} = useTranslation('core');
  const {id: userId} = useCurrentUser();
  const feed = useInfiniteQuery(activityFeedQuery);

  async function loadMore() {
    // A change may be reloading the pages, which would otherwise swallow the press
    if (feed.isRefetching) {
      await feed.refetch({cancelRefetch: false});
    }
    await feed.fetchNextPage({cancelRefetch: false});
  }

  return {
    status: feed.data ? 'done' : feed.isError ? 'failed' : 'loading',
    entries: (feed.data ?? []).map(entry =>
      feedEntryRow(entry, userId, {t, language: i18n.language}),
    ),
    hasMore: feed.hasNextPage,
    isLoadingMore: feed.isFetchingNextPage,
    loadMoreFailed: feed.isFetchNextPageError,
    loadMore: () => {
      void loadMore();
    },
    retry: () => {
      void feed.refetch();
    },
  };
}

/**
 * Returns the entry as its line shows it to the current User, whose ID is `userId`, in the language
 * that `t` translates into. It names 4 Contents, or the first 3 when there are more: "1 more" would
 * take the room of the one it hides.
 */
export function feedEntryRow(
  entry: api.FeedEntry,
  userId: api.UserId,
  {t, language, now = Date.now()}: {t: TFunction<'core'>; language: string; now?: number},
): FeedEntryRow {
  const hasThemAll = entry.content_count <= MAX_NAMED_CONTENTS;
  const contents = hasThemAll ? entry.contents : entry.contents.slice(0, MAX_NAMED_CONTENTS - 1);
  const moreCount = entry.content_count - contents.length;

  const names = contents.map(content => finishedContentName(content, t));
  if (moreCount > 0) {
    names.push(t($ => $.core.home.moreContents, {count: moreCount}));
  }
  return {
    id: entry.id,
    user: entry.user,
    isYours: entry.user.id === userId,
    contentList: nameList(names, t),
    contents,
    moreCount,
    time: formatTimeAgo(entry.latest_at, language, now),
  };
}

/** Returns the title with what the User finished of it: "Night Shift S01E02", or "(3 episodes)". */
function finishedContentName({title, media}: api.FeedContent, t: TFunction<'core'>): string {
  if (media.length > 1) {
    return t($ => $.core.home.finishedEpisodes, {title, count: media.length});
  }
  const episode = episodesCode(media);
  return episode === null ? title : `${title} ${episode}`;
}

/** Returns the entries without those already listed. */
function uniqueEntries(entries: api.FeedEntry[]): api.FeedEntry[] {
  const entriesById = new Map<string, api.FeedEntry>();
  for (const entry of entries) {
    if (!entriesById.has(entry.id)) {
      entriesById.set(entry.id, entry);
    }
  }
  return [...entriesById.values()];
}
