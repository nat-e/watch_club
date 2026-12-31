/**
 * Content Requests: Users request a Content that isn't in the Library, and follow it in My Requests
 * until it's ready, as both apps show them.
 */
import {
  mutationOptions,
  type QueryClient,
  type QueryKey,
  queryOptions,
  useMutation,
  useQuery,
} from '@tanstack/react-query';
import * as api from '@watchclub/api';
import type {TFunction} from 'i18next';
import {useTranslation} from 'react-i18next';
import {longDate} from '../contents/content';
import {
  type LibraryOffer,
  PLAY_STATES_QUERY_KEY,
  playStateQuery,
  useLibraryOffer,
} from '../contents/play-state';

/** The query of My Requests: the Content Requests the User follows. */
export const myRequestsQuery = queryOptions(api.listMyRequestsOptions());

/**
 * The query of the number of the User's Unseen Content Requests, those they followed or that
 * completed since they last opened My Requests, which its link shows.
 */
export const unseenCountQuery = queryOptions(api.countUnseenRequestsOptions());

/**
 * Returns the queries to reload once what a Content offers changed: its play state, My Requests and
 * the number of Unseen ones, which all show its Content Request.
 */
export function queryKeysShowingAvailability(contentId: string): QueryKey[] {
  return [playStateQuery(contentId).queryKey, myRequestsQuery.queryKey, unseenCountQuery.queryKey];
}

/**
 * Returns the queries to reload once what any Content offers may have changed, such as after a
 * Source was deleted: the same ones, with every Content's play state.
 */
export function queryKeysShowingEveryAvailability(): QueryKey[] {
  return [PLAY_STATES_QUERY_KEY, myRequestsQuery.queryKey, unseenCountQuery.queryKey];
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

/** What a Content's Play or Request button offers the User: Read in place of Play for a Book. */
export type PlayOrRequest = LibraryOffer | RequestOffer | RequestedOffer;

/** What a Play or Request button does when the User presses it, and what to tell them after. */
export type OfferAction = () => Promise<RequestMessage>;

/**
 * Request the Content, or nothing to do while the app loads what it offers, or when nobody can
 * request it.
 */
export interface RequestOffer {
  kind: 'request';
  /** The action, "Request" */
  label: string;
  /** The action and the Content's title, for a button that shows only its icon */
  labelWithTitle: string;
  /**
   * Requests the Content and returns what to tell the User. Null while the app loads what the
   * Content offers, while it's sending the request, and when nobody can request the Content: the
   * button then shows as disabled.
   */
  action: OfferAction | null;
  /** The reason nobody can request the Content, or null */
  disabledReason: string | null;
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
 * its Conversations, Playlists and the posters of Browse and My Requests all show it. Each app only
 * draws it.
 */
export function usePlayOrRequest(content: RequestableContent): PlayOrRequest {
  const {t} = useTranslation('core');
  const {data: playState} = useQuery(playStateQuery(content.id));
  const requestContent = useMutation(contentRequestMutation);
  const libraryOffer = useLibraryOffer(content, playState?.watch_progress.next_media ?? null);
  const sentMessage = useRequestSentMessage(content.title, content.content_type);
  const statusWords = useRequestStatusWords();

  const availability = playState?.availability;
  if (availability?.kind === 'in_library') {
    return libraryOffer;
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

  const canRequest = availability?.kind === 'requestable' && !requestContent.isPending;
  return {
    kind: 'request',
    label: t($ => $.core.contents.request),
    labelWithTitle: t($ => $.core.contents.requestContent, {title: content.title}),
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
    disabledReason:
      availability?.kind === 'not_requestable'
        ? notRequestableMessage(availability, content.content_type, t)
        : null,
  };
}

/**
 * Returns the message that says why nobody can request a Content of this type. Older servers give no
 * reason, as the only one was that the Instance has no Source to download it.
 */
function notRequestableMessage(
  {reason}: {reason?: api.NotRequestableReason},
  contentType: api.ContentType,
  t: TFunction<'core'>,
): string {
  switch (reason) {
    case 'not_open_content':
      return t($ => $.core.contents.copyrighted);
    case 'no_source':
    case undefined:
      return noSourceMessage(contentType, t);
  }
}

/** Returns the message that says the Instance has no Source to download this type of Content. */
function noSourceMessage(contentType: api.ContentType, t: TFunction<'core'>): string {
  switch (contentType) {
    case 'movie':
      return t($ => $.core.contents.notRequestable, {context: 'movie'});
    case 'tv_show':
      return t($ => $.core.contents.notRequestable, {context: 'tvShow'});
    case 'sports_event':
      return t($ => $.core.contents.notRequestable, {context: 'sportsEvent'});
    case 'book':
      return t($ => $.core.contents.notRequestable, {context: 'book'});
  }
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
 * Reloads My Requests and the number of Unseen ones, as when My Requests comes back into view in the
 * mobile app, whose tabs stay loaded rather than opening again. The changes stream doesn't tell that
 * the User saw them on another device, or that a new episode of a TV Show aired.
 */
export async function reloadMyRequests(queryClient: QueryClient): Promise<void> {
  // Together, as `markRequestsSeen` only clears the number when My Requests shows Unseen ones
  await Promise.all([
    queryClient.invalidateQueries({queryKey: myRequestsQuery.queryKey}),
    queryClient.invalidateQueries({queryKey: unseenCountQuery.queryKey}),
  ]);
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
 * Returns the words My Requests shows for a Content Request on the way: a longer message when it's
 * not found or stuck, which asks the User to tell the Instance Administrator, how many of a TV
 * Show's episodes are ready once some are, else its status's words.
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
