/**
 * Content Requests: Users request a Movie, a TV Show or a Book that isn't in the Library, and follow
 * it in My Requests until it's ready, as both apps show them.
 */
import {mutationOptions, type QueryClient, queryOptions, useQuery} from '@tanstack/react-query';
import * as api from '@watchclub/api';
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

/** Returns the key of the query of what a Content's Play or Request button offers. */
export function availabilityKey(contentId: string) {
  return ['availability', contentId] as const;
}

/**
 * Returns the query of what a Content's Play or Request button offers the User: Play once it's in
 * the Library, Request, or the status of the Content Request they follow, which it reloads every 10
 * seconds while it's in progress.
 */
export function availabilityQuery(contentId: string) {
  return queryOptions({
    queryKey: availabilityKey(contentId),
    queryFn: async ({signal}): Promise<api.Availability> => {
      const {data} = await api.getAvailabilities({
        // biome-ignore lint/style/useNamingConvention: the API's parameters are snake_case
        query: {content_ids: [contentId]},
        signal,
        throwOnError: true,
      });
      const availability = data[contentId];
      if (!availability) {
        throw new Error('The API answered about another Content');
      }
      return availability;
    },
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
    queryClient.invalidateQueries({queryKey: availabilityKey(contentId)}),
    queryClient.invalidateQueries({queryKey: myRequestsQuery.queryKey}),
    queryClient.invalidateQueries({queryKey: unseenCountQuery.queryKey}),
  ]);
}

/** My Requests, as its screen shows them. */
export interface MyRequestsScreen {
  /** The progress of loading them: they load when the screen opens */
  status: 'loading' | 'failed' | 'done';
  /** The Completed ones: the Unseen first, then the last completed first */
  ready: api.ReadyRequest[];
  /** The others: the Unseen first, then the last followed first */
  onTheWay: api.RequestOnTheWay[];
  /** Loads them again, after they failed */
  retry: () => void;
}

/**
 * Returns My Requests. The Unseen ones stay Unseen while the User looks at them, as the count
 * beside its link: `markRequestsSeen` saves that they saw them once they leave.
 */
export function useMyRequests(): MyRequestsScreen {
  const myRequests = useQuery(myRequestsQuery);
  return {
    status: myRequests.data ? 'done' : myRequests.isError ? 'failed' : 'loading',
    ready: myRequests.data?.ready ?? [],
    onTheWay: myRequests.data?.on_the_way ?? [],
    retry: () => {
      void myRequests.refetch();
    },
  };
}

/**
 * Saves that the User saw their Unseen Content Requests, when they leave My Requests, so that the
 * count beside its link and the New badges clear together. Does nothing when My Requests showed
 * none, and leaves them Unseen when saving fails.
 */
export async function markRequestsSeen(queryClient: QueryClient): Promise<void> {
  const shown = queryClient.getQueryData(myRequestsQuery.queryKey);
  const hasUnseen =
    shown !== undefined && [...shown.ready, ...shown.on_the_way].some(request => request.is_unseen);
  if (!hasUnseen) {
    return;
  }

  const {error} = await api.markMyRequestsSeen();
  if (error) {
    return;
  }
  queryClient.setQueryData(myRequestsQuery.queryKey, cached =>
    cached === undefined
      ? cached
      : {
          // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
          ready: cached.ready.map(request => ({...request, is_unseen: false})),
          on_the_way: cached.on_the_way.map(request => ({...request, is_unseen: false})),
          // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
        },
  );
  await queryClient.invalidateQueries({queryKey: unseenCountQuery.queryKey});
}

/**
 * Returns how much of a Content Request's download is done, from 0 to 100, while a Source downloads
 * it, or null.
 */
export function downloadedPercent(status: api.ContentRequestStatus): number | null {
  return status.kind === 'downloading' ? status.percent : null;
}

/**
 * Returns the message that confirms the request of a Content with this title and type, which Users
 * watch, or read for a Book.
 */
export function useRequestSentMessage(title: string, contentType: api.ContentType): string {
  const {t} = useTranslation('core');
  return contentType === 'book'
    ? t($ => $.core.contents.requestSent, {title, context: 'book'})
    : t($ => $.core.contents.requestSent, {title});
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

/**
 * Returns the words My Requests shows for a Content Request on the way, as in the Phoenix app: a
 * longer message when it's not found or stuck, which asks the User to tell the Instance
 * Administrator, how many of a TV Show's episodes are ready once some are, else its status's words.
 */
export function useRequestOnTheWayWords(): (request: api.RequestOnTheWay) => string {
  const {t} = useTranslation('core');
  const statusWords = useRequestStatusWords();
  return request => {
    if (request.status.kind === 'not_found') {
      return t($ => $.core.myRequests.notFound);
    }
    if (request.status.kind === 'failed') {
      return t($ => $.core.myRequests.stuck);
    }

    const episodes = request.episodes;
    if (episodes !== null && episodes.ready > 0) {
      return t($ => $.core.myRequests.episodesReady, {
        ready: episodes.ready,
        count: episodes.aired,
      });
    }
    return statusWords(request.status);
  };
}
