/**
 * Content Requests: Users request a Movie, a TV Show or a Book that isn't in the Library, and follow
 * it in My Requests until it's ready, as both apps show them.
 */
import {AsyncBatcher} from '@tanstack/pacer';
import {
  mutationOptions,
  type QueryClient,
  type QueryKey,
  queryOptions,
  useMutation,
  useQuery,
} from '@tanstack/react-query';
import * as api from '@watchclub/api';
import {useTranslation} from 'react-i18next';
import {longDate, usePlayLabel} from '../contents/content';
import {mediaToPlay} from '../playback/player';

/**
 * The most Contents one call asks about, under the limit the API's document gives `content_ids`:
 * it keeps the URL around 2.4 kB, and splits a burst, such as a page of posters, into calls of the
 * same size.
 */
export const MAX_CONTENTS_PER_CALL = 50;

/** Returns the key of the query of what a Content's Play or Request button offers. */
export function availabilityKey(contentId: string) {
  return ['availability', contentId] as const;
}

/**
 * Returns the query of what a Content's Play or Request button offers the User: Play once it's in
 * the Library, Request, or the status of the Content Request they follow. Each Content has its own
 * query, and the buttons that ask in the same tick share one call to the API.
 */
export function availabilityQuery(contentId: string) {
  return queryOptions({
    queryKey: availabilityKey(contentId),
    // The call is shared: a screen the User leaves doesn't cancel what the others wait for
    queryFn: ({client}) =>
      new Promise<api.Availability>((resolve, reject) => {
        void getClientAvailabilityBatcher(client).addItem({contentId, resolve, reject});
      }),
  });
}

/** One button's wait for a Content's Availability, which its batch's answer ends. */
interface AvailabilityRequest {
  contentId: string;
  resolve: (availability: api.Availability) => void;
  reject: (error: Error) => void;
}

/**
 * The batcher of each query client, so that a batch never outlives the client that started it,
 * such as over a sign-out.
 */
const AVAILABILITY_BATCHERS = new WeakMap<QueryClient, AsyncBatcher<AvailabilityRequest>>();

/** Returns the client's batcher, which asks the API about the Contents of one tick in one call. */
function getClientAvailabilityBatcher(queryClient: QueryClient): AsyncBatcher<AvailabilityRequest> {
  const batcher = AVAILABILITY_BATCHERS.get(queryClient) ?? createAvailabilityBatcher();
  AVAILABILITY_BATCHERS.set(queryClient, batcher);
  return batcher;
}

/**
 * Returns a batcher that asks the API about the Contents of one tick in one call, and hands each
 * button waiting for one its own answer, or the call's failure.
 */
function createAvailabilityBatcher(): AsyncBatcher<AvailabilityRequest> {
  return new AsyncBatcher<AvailabilityRequest>(
    async requests => {
      const {data: availabilityByContent} = await api.getAvailabilityByContent({
        // biome-ignore lint/style/useNamingConvention: the API's parameters are snake_case
        query: {content_ids: requests.map(request => request.contentId)},
        throwOnError: true,
      });
      return availabilityByContent;
    },
    {
      maxSize: MAX_CONTENTS_PER_CALL,
      // The same tick: the batch is what the screen asked for while it rendered
      wait: 0,
      onSuccess: (availabilities: api.GetAvailabilityByContentResponse, requests) => {
        for (const request of requests) {
          const availability = availabilities[request.contentId];
          if (availability) {
            request.resolve(availability);
          } else {
            request.reject(new Error('The API answered about other Contents'));
          }
        }
      },
      onError: (error, requests) => {
        for (const request of requests) {
          request.reject(error);
        }
      },
    },
  );
}

/** The query of My Requests: the Content Requests the User follows. */
export const myRequestsQuery = queryOptions(api.listMyRequestsOptions());

/**
 * The query of the number of the User's Unseen Content Requests, those they followed or that
 * completed since they last opened My Requests, which its link shows.
 */
export const unseenCountQuery = queryOptions(api.countUnseenRequestsOptions());

/**
 * Returns the queries to reload once what a Content offers changed: its Play or Request button, My
 * Requests and the number of Unseen ones, which all show its Content Request.
 */
export function queryKeysShowingAvailability(contentId: string): QueryKey[] {
  return [availabilityKey(contentId), myRequestsQuery.queryKey, unseenCountQuery.queryKey];
}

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
  await Promise.all(
    queryKeysShowingAvailability(contentId).map(queryKey =>
      queryClient.invalidateQueries({queryKey}),
    ),
  );
}

/** A Content as a Play or Request button knows it, from any screen that shows one. */
export interface RequestableContent {
  id: string;
  title: string;
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  content_type: api.ContentType;
}

/** What a Content's Play or Request button offers the User. */
export type PlayOrRequest = PlayOffer | RequestOffer | RequestedOffer;

/** What a Play or Request button does when the User presses it, and what to tell them after. */
export type OfferAction = () => Promise<RequestMessage>;

/** Play the Content, which is in the Library, or Read it for a Book. */
export interface PlayOffer {
  kind: 'play';
  /** The action, "Play" or "Read" */
  label: string;
  /** The action and the Content's title, for a button that shows only its icon */
  labelWithTitle: string;
  /**
   * The Media the Player opens, which the API names: a Movie's, or a TV Show's first Episode in
   * the Library. Null for a Book, which Users read, and for the Content Types the Player doesn't
   * play yet, so the button shows as disabled.
   */
  mediaId: string | null;
}

/** Request the Content, or nothing to do while the app loads what it offers. */
export interface RequestOffer {
  kind: 'request';
  /** The action, "Request" */
  label: string;
  /** The action and the Content's title, for a button that shows only its icon */
  labelWithTitle: string;
  /**
   * Requests the Content and returns what to tell the User. Null while the app loads what the
   * Content offers, while it's sending the request, and for the Content Types nobody can request
   * yet: the button then shows as disabled.
   */
  action: OfferAction | null;
}

/** How far the Content Request the User follows got. */
export interface RequestedOffer {
  kind: 'requested';
  /** The Content Request's status, for its icon */
  status: api.ContentRequestStatus;
  /** Its words, such as "52% downloaded" */
  words: string;
  /** The Content's title and the words, for a button that shows only its icon */
  labelWithTitle: string;
  /** How much is downloaded, from 0 to 100, or null while there's nothing to show */
  percent: number | null;
  /** The percentage as the User reads it, such as "52%", while a Source downloads it */
  percentText: string | null;
  /** Whether it stopped on its own: the download failed, or the Content isn't out yet */
  isStuck: boolean;
}

/** What to tell the User once they asked for a Content. */
export interface RequestMessage {
  /** Whether the API took the request */
  isSent: boolean;
  /** The message to show them */
  text: string;
}

/**
 * Returns what a Content's Play or Request button offers the User and what it does, as its page,
 * its Conversations and Browse's posters all show it. Each app only draws it.
 */
export function usePlayOrRequest(content: RequestableContent): PlayOrRequest {
  const {t} = useTranslation('core');
  const {data: availability} = useQuery(availabilityQuery(content.id));
  const requestContent = useMutation(contentRequestMutation);
  const playLabel = usePlayLabel(content.content_type);
  const sentMessage = useRequestSentMessage(content.title, content.content_type);
  const statusWords = useRequestStatusWords();
  const withTitle = (action: string) =>
    t($ => $.core.contents.actionOnContent, {action, title: content.title});

  if (availability?.kind === 'in_library') {
    return {
      kind: 'play',
      label: playLabel,
      labelWithTitle: withTitle(playLabel),
      mediaId: mediaToPlay(availability, content.content_type),
    };
  }

  if (availability?.kind === 'requested') {
    const {status} = availability;
    const words = statusWords(status);
    return {
      kind: 'requested',
      status,
      words,
      labelWithTitle: t($ => $.core.contents.requestStatus, {title: content.title, status: words}),
      // Full while WatchClub imports it: the download is over
      percent: status.kind === 'importing' ? 100 : downloadedPercent(status),
      percentText:
        status.kind === 'downloading'
          ? t($ => $.core.contents.percent, {percent: status.percent})
          : null,
      isStuck: status.kind === 'failed' || status.kind === 'not_released',
    };
  }

  const requestLabel = t($ => $.core.contents.request);
  const canRequest = availability?.kind === 'requestable' && !requestContent.isPending;
  return {
    kind: 'request',
    label: requestLabel,
    labelWithTitle: withTitle(requestLabel),
    action: canRequest
      ? async () => {
          try {
            await requestContent.mutateAsync(content.id);
          } catch {
            return {isSent: false, text: t($ => $.core.contents.requestFailed)};
          }
          return {isSent: true, text: sentMessage};
        }
      : null,
  };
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
