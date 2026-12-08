/**
 * Content Requests: Users request a Movie that isn't in the Library, and follow it in My Requests
 * until it's ready, as both apps show them.
 */
import {
  mutationOptions,
  type QueryClient,
  queryOptions,
  useMutation,
  useQuery,
} from '@tanstack/react-query';
import * as api from '@watchclub/api';
import {useEffect, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {longDate} from '../contents/content';

/** The time between two reloads of a screen that shows a Content Request in progress */
const REFRESH_INTERVAL_MS = 10_000;

/** The time between two reloads of the number of Unseen Content Requests */
const UNSEEN_COUNT_REFRESH_INTERVAL_MS = 60_000;

/**
 * Returns whether the screens that show a Content Request Status reload it every 10 seconds: while
 * a Source looks for its Content for the first minutes, downloads it, or WatchClub imports it. The
 * other statuses change rarely, such as Not Found while the Sources keep looking, and reload with
 * the screen.
 */
export function needsFrequentRefresh(status: api.ContentRequestStatus): boolean {
  switch (status.kind) {
    case 'searching':
    case 'downloading':
    case 'importing':
      return true;
    case 'not_found':
    case 'not_released':
    case 'failed':
    case 'completed':
      return false;
  }
}

/**
 * Returns the query of what a Content's page offers the User: Play once it's in the Library,
 * Request, or the status of the Content Request they follow, which it reloads every 10 seconds while
 * it's in progress.
 */
export function availabilityQuery(contentId: string) {
  return queryOptions({
    // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
    ...api.getAvailabilityOptions({path: {content_id: contentId}}),
    refetchInterval: query => {
      const availability = query.state.data;
      const isRefreshing =
        availability?.kind === 'requested' && needsFrequentRefresh(availability.status);
      return isRefreshing ? REFRESH_INTERVAL_MS : false;
    },
  });
}

/**
 * The query of My Requests: the Content Requests the User follows, which it reloads every 10
 * seconds while one on the way is in progress.
 */
export const myRequestsQuery = queryOptions({
  ...api.listMyRequestsOptions(),
  refetchInterval: query => {
    const onTheWay = query.state.data?.on_the_way ?? [];
    const isRefreshing = onTheWay.some(request => needsFrequentRefresh(request.status));
    return isRefreshing ? REFRESH_INTERVAL_MS : false;
  },
});

/**
 * The query of the number of the User's Unseen Content Requests, those they followed or that
 * completed since they last opened My Requests, which its link shows. It reloads every minute, so
 * that the link shows a Content Request that completed while the User looks at another screen.
 */
export const unseenCountQuery = queryOptions({
  ...api.countUnseenRequestsOptions(),
  refetchInterval: UNSEEN_COUNT_REFRESH_INTERVAL_MS,
});

/**
 * The mutation that requests a Content for the User: Request Content, or Get Notified once somebody
 * else requested it. It then reloads what the Content's page offers, and My Requests. Named apart
 * from the API client's `requestContentMutation`, which doesn't reload them.
 */
export const contentRequestMutation = mutationOptions({
  mutationFn: async (contentId: string) => {
    // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
    await api.requestContent({path: {content_id: contentId}, throwOnError: true});
  },
  onSuccess: async (_result, contentId, _onMutateResult, {client}) => {
    await reloadRequests(client, contentId);
  },
});

/**
 * The mutation that makes the User stop getting notified about a Content's Content Request, which
 * leaves their My Requests. It then reloads My Requests, and what the Content's page offers.
 */
export const stopNotificationsMutation = mutationOptions({
  mutationFn: async (contentId: string) => {
    // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
    await api.stopGettingNotified({path: {content_id: contentId}, throwOnError: true});
  },
  onSuccess: async (_result, contentId, _onMutateResult, {client}) => {
    await reloadRequests(client, contentId);
  },
});

/**
 * Reloads My Requests, the number of Unseen ones, and what the Content's page offers, after the User
 * changed what they follow.
 */
async function reloadRequests(queryClient: QueryClient, contentId: string): Promise<void> {
  await Promise.all([
    queryClient.invalidateQueries({queryKey: availabilityQuery(contentId).queryKey}),
    queryClient.invalidateQueries({queryKey: myRequestsQuery.queryKey}),
    queryClient.invalidateQueries({queryKey: unseenCountQuery.queryKey}),
  ]);
}

/** A Completed Content Request in My Requests. */
export interface ReadyRequestItem {
  content: api.RequestedContent;
  /** Whether it was Unseen when My Requests opened, which shows it as new until it closes */
  isNew: boolean;
}

/** A Content Request in My Requests that isn't Completed yet. */
export interface OnTheWayItem {
  content: api.RequestedContent;
  status: api.ContentRequestStatus;
  /** Whether it was Unseen when My Requests opened, which shows it as new until it closes */
  isNew: boolean;
}

/** My Requests, as its screen shows them. */
export interface MyRequestsScreen {
  /** The progress of loading them: they load when the screen opens */
  status: 'loading' | 'failed' | 'done';
  /** The Completed ones: the new ones first, then the last completed first */
  ready: ReadyRequestItem[];
  /** The others: the new ones first, then the last followed first */
  onTheWay: OnTheWayItem[];
  /** Loads them again, after they failed */
  retry: () => void;
}

/**
 * Returns My Requests, and saves that the User saw them once they load from the server, which then
 * no longer count beside its link. Those that were Unseen then stay new until the screen closes,
 * even once it reloads them.
 */
export function useMyRequests(): MyRequestsScreen {
  const myRequests = useQuery(myRequestsQuery);
  const [newContentIds, setNewContentIds] = useState<ReadonlySet<string> | null>(null);
  // Once, from the first answer since the screen opened, rather than from a cached one that may
  // be older, which a failed fetch keeps: a state set while drawing, as React allows for state that
  // follows other values
  if (myRequests.isSuccess && myRequests.isFetchedAfterMount && newContentIds === null) {
    setNewContentIds(
      new Set(
        [...myRequests.data.ready, ...myRequests.data.on_the_way]
          .filter(request => request.is_unseen)
          .map(request => request.content.id),
      ),
    );
  }

  const {mutate: saveSeen} = useMutation({
    mutationFn: async () => {
      await api.markMyRequestsSeen({throwOnError: true});
    },
    onSuccess: (_result, _variables, _onMutateResult, {client}) => {
      client.setQueryData(unseenCountQuery.queryKey, {count: 0});
      client.setQueryData(myRequestsQuery.queryKey, cached =>
        cached === undefined
          ? cached
          : {
              // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
              ready: cached.ready.map(request => ({...request, is_unseen: false})),
              on_the_way: cached.on_the_way.map(request => ({...request, is_unseen: false})),
              // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
            },
      );
    },
  });
  const hasNewRequests = (newContentIds?.size ?? 0) > 0;
  useEffect(() => {
    if (hasNewRequests) {
      saveSeen();
    }
  }, [hasNewRequests, saveSeen]);

  const isNew = (request: {content: api.RequestedContent}) =>
    newContentIds?.has(request.content.id) ?? false;
  const ready: ReadyRequestItem[] = (myRequests.data?.ready ?? []).map(request => ({
    content: request.content,
    isNew: isNew(request),
  }));
  const onTheWay: OnTheWayItem[] = (myRequests.data?.on_the_way ?? []).map(request => ({
    content: request.content,
    status: request.status,
    isNew: isNew(request),
  }));
  // Stable, so the new ones lead, as when they first loaded
  const newFirst = (first: {isNew: boolean}, second: {isNew: boolean}) =>
    Number(second.isNew) - Number(first.isNew);
  ready.sort(newFirst);
  onTheWay.sort(newFirst);
  return {
    status: myRequests.data ? 'done' : myRequests.isError ? 'failed' : 'loading',
    ready,
    onTheWay,
    retry: () => {
      void myRequests.refetch();
    },
  };
}

/**
 * Returns how much of a Content Request's download is done, from 0 to 100, while a Source downloads
 * it, or null.
 */
export function downloadedPercent(status: api.ContentRequestStatus): number | null {
  return status.kind === 'downloading' ? status.percent : null;
}

/** Returns the words of a Content Request Status, such as "52% downloaded". */
export function useRequestStatusWords(): (status: api.ContentRequestStatus) => string {
  const {t, i18n} = useTranslation('core');
  return status => {
    switch (status.kind) {
      case 'searching':
        return t($ => $.core.requestStatuses.searching);
      case 'not_found':
        return t($ => $.core.requestStatuses.notFound);
      case 'not_released':
        return t($ => $.core.requestStatuses.notReleased, {
          date: longDate(status.release_date, i18n.language),
        });
      case 'downloading':
        return t($ => $.core.requestStatuses.downloading, {percent: status.percent});
      case 'importing':
        return t($ => $.core.requestStatuses.importing);
      case 'failed':
        return t($ => $.core.requestStatuses.failed);
      case 'completed':
        return t($ => $.core.requestStatuses.completed);
    }
  };
}
