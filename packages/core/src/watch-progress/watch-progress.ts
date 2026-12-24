/**
 * Watch Progress: what the User watched, how far they got, marking a Content, a season or an Episode
 * as watched or not, a Content's Watchers, and Continue Watching, as both apps show them. The Player
 * saves how far they got through `position-reporter.ts`.
 */
import {
  type Mutation,
  mutationOptions,
  type QueryClient,
  type QueryKey,
  queryOptions,
  useMutation,
  useMutationState,
  useQuery,
  useQueryClient,
} from '@tanstack/react-query';
import * as api from '@watchclub/api';
import type {TFunction} from 'i18next';
import {useTranslation} from 'react-i18next';
import {currentUserQuery, useCurrentUser} from '../accounts/current-user';
import {useFormatRuntime} from '../contents/content';
import {isReleased, type MediaGroup, useEpisodeDetails} from '../contents/media';
import {type PlayOffer, playStateQuery, usePlayOffer} from '../contents/play-state';
import {formatTimeAgo} from '../l10n';

/**
 * Returns the query of the User's progress in each Media of a Content they started, by Media ID,
 * such as a TV Show's Episodes.
 */
export function mediaWatchProgressQuery(contentId: string) {
  // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
  return queryOptions(api.getWatchProgressByMediaOptions({path: {content_id: contentId}}));
}

/** Returns the query of a Content's Watchers, the last watched first. */
export function watchersQuery(contentId: string) {
  // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
  return queryOptions(api.listWatchersOptions({path: {content_id: contentId}}));
}

/** The query of the User's Continue Watching, the last watched first. */
export const continueWatchingQuery = queryOptions(api.listContinueWatchingOptions());

/**
 * Returns the queries to reload once what the User watched of a Content changed: its play state,
 * its Episodes' progress, its Watchers, and Continue Watching.
 */
export function queryKeysShowingWatchProgress(contentId: string): QueryKey[] {
  return [
    playStateQuery(contentId).queryKey,
    mediaWatchProgressQuery(contentId).queryKey,
    watchersQuery(contentId).queryKey,
    continueWatchingQuery.queryKey,
  ];
}

/** Returns the key of the mutations of the User's marks in a Content, to find those still saving. */
function markWatchedKey(userId: api.UserId, contentId: string) {
  return ['markWatched', userId, contentId] as const;
}

/**
 * Returns the mutation that marks a Content as watched or not for the current User, whose ID is
 * `userId`, then reloads what shows it. Fails once another User signed in.
 */
export function markWatchedMutation(userId: api.UserId, contentId: string) {
  return mutationOptions({
    mutationKey: markWatchedKey(userId, contentId),
    // One at a time, so that the User's last press is the last one saved
    scope: {id: markWatchedKey(userId, contentId).join('/')},
    // Fails at once when the device is offline, rather than show as watched until it's back
    networkMode: 'always',
    mutationFn: async (watchedMark: api.WatchedMark, {client: queryClient}) => {
      // The User may have signed out while an earlier mark saved, so the session is someone else's
      if (!isCurrentUser(queryClient, userId)) {
        throw new Error('the User who made this mark signed out');
      }
      await api.markWatched({
        // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
        path: {content_id: contentId},
        body: watchedMark,
        throwOnError: true,
      });
    },
    // Saving until what shows it has reloaded, so the mark doesn't go back in between
    onSuccess: async (_result, _mark, _onMutateResult, {client}) => {
      await reloadWatchProgress(client, contentId);
    },
  });
}

/** Returns whether the User is still the one signed in. */
function isCurrentUser(queryClient: QueryClient, userId: api.UserId): boolean {
  return queryClient.getQueryData(currentUserQuery.queryKey)?.id === userId;
}

/** Reloads what shows the User's progress in the Content. */
export async function reloadWatchProgress(
  queryClient: QueryClient,
  contentId: string,
): Promise<void> {
  await Promise.all(
    queryKeysShowingWatchProgress(contentId).map(queryKey =>
      queryClient.invalidateQueries({queryKey}),
    ),
  );
}

/** A Content whose progress a screen shows. */
interface WatchableContent {
  id: string;
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  content_type: api.ContentType;
}

/** The state of a control that marks something as watched or not, and its press. */
interface WatchedToggle {
  /** Whether it's watched, or will be once the mark saves */
  isWatched: boolean;
  /**
   * Marks it as watched, or as not watched once it is. Null until its state loads, and while none
   * of its Episodes is released: the control then shows as disabled
   */
  toggle: (() => void) | null;
}

/** The control that marks a Content, a season or an Episode as watched or not. */
export interface MarkWatched extends WatchedToggle {
  /**
   * The control's name. A Content or a season shows it: "Mark as watched", then "Watched" once it
   * is. An Episode only shows a check, which it names for screen readers: "Watched episode 2"
   */
  label: string;
  /** The action of a press, in full, such as "Mark season 1 as not watched" */
  actionLabel: string;
}

/**
 * Returns the control that marks a whole Content as watched or not. As the ones below, it changes
 * at once, and goes back when saving fails: `onFailed` then gets the message to show.
 */
export function useMarkContentWatched(
  content: WatchableContent,
  onFailed: (message: string) => void,
): MarkWatched {
  const {t} = useTranslation('core');
  const {data: playState} = useQuery(playStateQuery(content.id));
  const {isWatched, toggle} = useWatchedToggle(content.id, {kind: 'all'}, onFailed, savingMarks => {
    const progress = playState?.watch_progress;
    if (!progress?.can_mark_watched) {
      return null;
    }
    // A mark of one Episode only counts once the play state reloads, which weighs them all
    const lastMark = savingMarks.findLast(mark => mark.scope.kind === 'all');
    return lastMark?.is_watched ?? progress.status === 'watched';
  });

  const {markLabel, markAction, unmarkAction} = useMarkContentWords(content.content_type);
  return {
    isWatched,
    toggle,
    label: isWatched ? watchedLabel(content.content_type, t) : markLabel,
    actionLabel: isWatched ? unmarkAction : markAction,
  };
}

/** The words of the control that marks a whole Content. */
interface MarkContentWords {
  /** The control's name while the Content isn't watched */
  markLabel: string;
  /** The action of a press that marks it, in full */
  markAction: string;
  /** The action of a press that marks it as not watched, in full */
  unmarkAction: string;
}

/** Returns the words that mark a Content of this type: a Book is read, and a TV Show has Episodes. */
function useMarkContentWords(contentType: api.ContentType): MarkContentWords {
  const {t} = useTranslation('core');
  const markAsWatched = t($ => $.core.watchProgress.markAsWatched);
  const markAsRead = t($ => $.core.watchProgress.markAsRead);

  switch (contentType) {
    case 'book':
      return {
        markLabel: markAsRead,
        markAction: markAsRead,
        unmarkAction: t($ => $.core.watchProgress.markAsNotRead),
      };
    case 'tv_show':
      return {
        markLabel: markAsWatched,
        markAction: t($ => $.core.watchProgress.markAllAsWatched),
        unmarkAction: t($ => $.core.watchProgress.markAllAsNotWatched),
      };
    case 'movie':
    case 'sports_event':
      return {
        markLabel: markAsWatched,
        markAction: markAsWatched,
        unmarkAction: t($ => $.core.watchProgress.markAsNotWatched),
      };
  }
}

/** Returns the control that marks a season of the TV Show with this ID as watched or not. */
export function useMarkSeasonWatched(
  tvShowId: string,
  season: MediaGroup,
  onFailed: (message: string) => void,
): MarkWatched {
  const {t} = useTranslation('core');
  const {data: progressByMedia} = useQuery(mediaWatchProgressQuery(tvShowId));
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  const scope: api.WatchedScope = {kind: 'group', group_number: season.number};
  const {isWatched, toggle} = useWatchedToggle(tvShowId, scope, onFailed, savingMarks =>
    progressByMedia ? areEpisodesWatched(season.media, progressByMedia, savingMarks) : null,
  );

  const {number} = season;
  return {
    isWatched,
    toggle,
    label: isWatched
      ? t($ => $.core.watchProgress.watched)
      : t($ => $.core.watchProgress.markAsWatched),
    actionLabel: isWatched
      ? t($ => $.core.watchProgress.markSeasonAsNotWatched, {number})
      : t($ => $.core.watchProgress.markSeasonAsWatched, {number}),
  };
}

/** Returns the control that marks an Episode of the TV Show with this ID as watched or not. */
export function useMarkEpisodeWatched(
  tvShowId: string,
  episode: api.Media,
  onFailed: (message: string) => void,
): MarkWatched {
  const {t} = useTranslation('core');
  const {number} = useEpisodeDetails(episode);
  const {data: progressByMedia} = useQuery(mediaWatchProgressQuery(tvShowId));
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  const scope: api.WatchedScope = {kind: 'media', media_id: episode.id};
  const {isWatched, toggle} = useWatchedToggle(tvShowId, scope, onFailed, savingMarks =>
    progressByMedia ? areEpisodesWatched([episode], progressByMedia, savingMarks) : null,
  );

  return {
    isWatched,
    toggle,
    label: t($ => $.core.episodes.watchedEpisode, {number}),
    actionLabel: isWatched
      ? t($ => $.core.watchProgress.markAsNotWatched)
      : t($ => $.core.watchProgress.markAsWatched),
  };
}

/**
 * Returns the state and the press of the control that marks what `scope` names in a Content.
 * `readIsWatched` says whether it's watched once the marks still saving are, in the order the User
 * made them, or null when that's unknown or can't be marked.
 */
function useWatchedToggle(
  contentId: string,
  scope: api.WatchedScope,
  onFailed: (message: string) => void,
  readIsWatched: (savingMarks: readonly api.WatchedMark[]) => boolean | null,
): WatchedToggle {
  const {t} = useTranslation('core');
  const {id: userId} = useCurrentUser();
  const savingMarks = useMutationState({
    filters: {mutationKey: markWatchedKey(userId, contentId), status: 'pending'},
    select: (mutation: Mutation<void, Error, api.WatchedMark>) => mutation.state.variables,
  }).filter(mark => mark !== undefined);
  const mark = useMutation({
    ...markWatchedMutation(userId, contentId),
    onError: (_error, _mark, _onMutateResult, {client}) => {
      // The next User has nothing to do with the marks of the one who signed out
      if (isCurrentUser(client, userId)) {
        onFailed(t($ => $.core.errors.somethingWentWrong));
      }
    },
  });

  const isWatched = readIsWatched(savingMarks);
  return {
    isWatched: isWatched === true,
    toggle:
      isWatched === null
        ? null
        : () => {
            // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
            mark.mutate({scope, is_watched: !isWatched});
          },
  };
}

/**
 * Returns whether the User watched all the released ones of these Episodes of a TV Show, once
 * `savingMarks` are saved, or null when none is released.
 */
export function areEpisodesWatched(
  episodes: readonly api.Media[],
  progressByMedia: {[mediaId: string]: api.MediaWatchProgress},
  savingMarks: readonly api.WatchedMark[],
): boolean | null {
  const released = episodes.filter(episode => isReleased(episode));
  if (released.length === 0) {
    return null;
  }
  return released.every(episode => {
    const lastMark = savingMarks.findLast(mark => isInScope(episode, mark.scope));
    return lastMark?.is_watched ?? progressByMedia[episode.id]?.is_watched ?? false;
  });
}

/** Returns whether the scope names the Episode. */
function isInScope(episode: api.Media, scope: api.WatchedScope): boolean {
  switch (scope.kind) {
    case 'all':
      return true;
    case 'group':
      return episode.group_number === scope.group_number;
    case 'media':
      return episode.id === scope.media_id;
  }
}

/** Returns the label of a Content that a User finished: "Watched", or "Read" for a Book. */
function watchedLabel(contentType: api.ContentType, t: TFunction<'core'>): string {
  return contentType === 'book'
    ? t($ => $.core.watchProgress.read)
    : t($ => $.core.watchProgress.watched);
}

/** The User's progress, as a progress bar shows it. */
export interface WatchedPercent {
  /** From 0 to 100 */
  percent: number;
  /** The bar's name for screen readers, such as "25% watched" */
  label: string;
}

/**
 * Returns how far the User is into a Movie or a Sports Event, or the share of a TV Show's released
 * Episodes they watched, or null when there's nothing to continue.
 */
export function useContentWatchedPercent(contentId: string): WatchedPercent | null {
  const {data: playState} = useQuery(playStateQuery(contentId));
  return useWatchedPercent(playState?.watch_progress.percent ?? null);
}

/** Returns how far the User is into an Episode of the TV Show, or null without a position. */
export function useEpisodeWatchedPercent(
  tvShowId: string,
  episodeId: string,
): WatchedPercent | null {
  const {data: progressByMedia} = useQuery(mediaWatchProgressQuery(tvShowId));
  return useWatchedPercent(progressByMedia?.[episodeId]?.percent ?? null);
}

/** Returns the percentage with its label, or null without one. */
function useWatchedPercent(percent: number | null): WatchedPercent | null {
  const {t} = useTranslation('core');
  return percent === null
    ? null
    : {percent, label: t($ => $.core.watchProgress.percentWatched, {percent})};
}

/** The badge of a Content that a User watched, or is watching, on its poster or on their avatar. */
export interface WatchBadge {
  isWatched: boolean;
  /** "Watched", or "Read" for a Book, or "Watching" */
  label: string;
}

/** Returns the badge of a Content's poster, or null when the User didn't start it. */
export function useWatchBadge(content: WatchableContent): WatchBadge | null {
  const {t} = useTranslation('core');
  const {data: playState} = useQuery(playStateQuery(content.id));

  switch (playState?.watch_progress.status) {
    case 'watched':
      return {isWatched: true, label: watchedLabel(content.content_type, t)};
    case 'in_progress':
      return {isWatched: false, label: t($ => $.core.watchProgress.watching)};
    case 'not_started':
    case undefined:
      return null;
  }
}

/** A Watcher, as a Content's page shows them. */
export interface WatcherCard {
  user: api.UserSummary;
  /** Their Username, or "You" */
  name: string;
  /** "Watched", "Read" or "Watching" */
  badge: WatchBadge;
  /** When they last watched it, such as "2 days ago" */
  lastWatched: string;
}

/** A Content's Watchers, as its page shows them. */
export interface WatchersOfContent {
  /** "Who watched it", or "Who read it" for a Book */
  heading: string;
  /** The last watched first, or null until they load, or when that fails */
  watchers: WatcherCard[] | null;
  /** The text to show without any Watcher, such as "Nobody has watched it yet." */
  emptyMessage: string;
}

/** Returns the Watchers of a Content, with their section's words. */
export function useWatchers(content: WatchableContent): WatchersOfContent {
  const {t, i18n} = useTranslation('core');
  const {id: userId} = useCurrentUser();
  const {data: watchers} = useQuery(watchersQuery(content.id));
  return watchersOfContent(watchers ?? null, content.content_type, userId, {
    t,
    language: i18n.language,
  });
}

/**
 * Returns the Watchers of a Content of this type, or null without them, as its page shows them to the
 * current User, whose ID is `userId`, in the language that `t` translates into.
 */
export function watchersOfContent(
  watchers: readonly api.Watcher[] | null,
  contentType: api.ContentType,
  userId: api.UserId,
  {t, language, now = Date.now()}: {t: TFunction<'core'>; language: string; now?: number},
): WatchersOfContent {
  const cards = watchers?.map<WatcherCard>(({user, is_watched, last_watched_at}) => ({
    user,
    name: user.id === userId ? t($ => $.core.watchProgress.you) : user.username,
    badge: {
      isWatched: is_watched,
      label: is_watched ? watchedLabel(contentType, t) : t($ => $.core.watchProgress.watching),
    },
    lastWatched: formatTimeAgo(last_watched_at, language, now),
  }));

  return {
    heading:
      contentType === 'book'
        ? t($ => $.core.watchProgress.whoReadIt)
        : t($ => $.core.watchProgress.whoWatchedIt),
    watchers: cards ?? null,
    emptyMessage: nobodyWatchedItMessage(contentType, t),
  };
}

/** Returns the message of a Content that nobody watched, which names its type in French. */
function nobodyWatchedItMessage(contentType: api.ContentType, t: TFunction<'core'>): string {
  switch (contentType) {
    case 'movie':
      return t($ => $.core.watchProgress.nobodyWatchedIt, {context: 'movie'});
    case 'tv_show':
      return t($ => $.core.watchProgress.nobodyWatchedIt, {context: 'tvShow'});
    case 'sports_event':
      return t($ => $.core.watchProgress.nobodyWatchedIt, {context: 'sportsEvent'});
    case 'book':
      return t($ => $.core.watchProgress.nobodyWatchedIt, {context: 'book'});
  }
}

/** Returns the key of the mutations that hide a Content for the User, to find those still saving. */
function hideKey(userId: api.UserId) {
  return ['hideFromContinueWatching', userId] as const;
}

/**
 * Returns the mutation that hides a Content from the Continue Watching of the current User, whose ID
 * is `userId`, until they play it again. It then reloads Continue Watching.
 */
export function hideMutation(userId: api.UserId) {
  return mutationOptions({
    mutationKey: hideKey(userId),
    // Fails at once when the device is offline, rather than hide it until it's back
    networkMode: 'always',
    mutationFn: async (contentId: string) => {
      // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
      await api.hideFromContinueWatching({path: {content_id: contentId}, throwOnError: true});
    },
    // Saving until Continue Watching has reloaded, so the Content doesn't come back in between
    onSuccess: async (_result, _contentId, _onMutateResult, {client}) => {
      await client.invalidateQueries({queryKey: continueWatchingQuery.queryKey});
    },
  });
}

/** The message that tells the User whether a Content they hid is hidden. */
export interface HideMessage {
  /** Whether the API hid it: otherwise, it's back */
  isHidden: boolean;
  /** The message to show them */
  text: string;
}

/** The User's Continue Watching, as Home shows it. */
export interface ContinueWatching {
  /** The progress of loading it: it loads when Home opens */
  status: 'loading' | 'failed' | 'done';
  /** The last watched first, without those the User is hiding */
  items: api.ContinueWatchingItem[];
  /**
   * Hides the item's Content at once, and returns the message to show once it's saved, or null when
   * the User signed out meanwhile
   */
  hide: (item: api.ContinueWatchingItem) => Promise<HideMessage | null>;
  /** Loads it again, after it failed */
  retry: () => void;
}

/** Returns the User's Continue Watching. */
export function useContinueWatching(): ContinueWatching {
  const {t} = useTranslation('core');
  const queryClient = useQueryClient();
  const {id: userId} = useCurrentUser();
  const continueWatching = useQuery(continueWatchingQuery);
  const hideContent = useMutation(hideMutation(userId));
  const hidingContentIds = useMutationState({
    filters: {mutationKey: hideKey(userId), status: 'pending'},
    select: (mutation: Mutation<void, Error, string>) => mutation.state.variables,
  });

  const items = continueWatching.data ?? [];
  return {
    status: continueWatching.data ? 'done' : continueWatching.isError ? 'failed' : 'loading',
    items: items.filter(item => !hidingContentIds.includes(item.content.id)),
    hide: async ({content}) => {
      const isHidden = await hideContent.mutateAsync(content.id).then(
        () => true,
        () => false,
      );
      // The next User has nothing to do with what the one who signed out hid
      if (!isCurrentUser(queryClient, userId)) {
        return null;
      }
      return isHidden
        ? {isHidden, text: t($ => $.core.home.hidden, {title: content.title})}
        : {isHidden, text: t($ => $.core.errors.somethingWentWrong)};
    },
    retry: () => {
      void continueWatching.refetch();
    },
  };
}

/** A Content the User is in the middle of, as Home shows it beside its title and its picture. */
export interface ContinueWatchingCard {
  play: PlayOffer;
  /** The User's progress in the Media they watch next, or null when they haven't started it */
  watched: WatchedPercent | null;
  /**
   * The time left of the Media they watch next, such as "42 min left", or "Not started". Null when
   * they haven't started it and it isn't in the Library, as Play then says why it's disabled
   */
  timeLeft: string | null;
  /**
   * The line under the title in Up next: the Episode and the time left, such as "S01E04 · 42 min
   * left", or the reason Play is disabled
   */
  details: string;
}

/** Returns the item as Home shows it. */
export function useContinueWatchingCard({
  content,
  next_media,
  percent,
  seconds_left,
}: api.ContinueWatchingItem): ContinueWatchingCard {
  const {t} = useTranslation('core');
  const play = usePlayOffer(content, next_media);
  const watched = useWatchedPercent(percent);
  const startedTimeLeft = useTimeLeft(seconds_left);

  const notStarted = play.missingMessage === null ? t($ => $.core.home.notStarted) : null;
  const timeLeft = startedTimeLeft ?? notStarted;
  const episodeAndTimeLeft = [play.episode, timeLeft].filter(part => part !== null).join(' · ');
  return {play, watched, timeLeft, details: play.missingMessage ?? episodeAndTimeLeft};
}

/** Returns the time left of a video, such as "42 min left", or null without one. */
function useTimeLeft(secondsLeft: number | null): string | null {
  const {t} = useTranslation('core');
  const formatRuntime = useFormatRuntime();
  if (secondsLeft === null) {
    return null;
  }
  // A minute at least, as a short video's end would show as "0 min left"
  return t($ => $.core.home.timeLeft, {time: formatRuntime(Math.max(secondsLeft, 60))});
}
