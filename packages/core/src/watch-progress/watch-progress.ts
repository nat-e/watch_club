/**
 * Watch Progress: what the User watched, and marking a Content, a season or an Episode as watched
 * or not, as both apps show them.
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
} from '@tanstack/react-query';
import * as api from '@watchclub/api';
import {useTranslation} from 'react-i18next';
import {isReleased, mediaQuery} from '../contents/media';
import {playStateQuery} from '../contents/play-state';

/**
 * Returns the query of the User's progress in each Media of a Content they started, by Media ID,
 * such as a TV Show's Episodes.
 */
export function mediaWatchProgressQuery(contentId: string) {
  // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
  return queryOptions(api.getWatchProgressByMediaOptions({path: {content_id: contentId}}));
}

/**
 * Returns the queries to reload once what the User watched of a Content changed: its play state,
 * and its Episodes' progress.
 */
export function queryKeysShowingWatchProgress(contentId: string): QueryKey[] {
  return [playStateQuery(contentId).queryKey, mediaWatchProgressQuery(contentId).queryKey];
}

/** Marks what a scope names in a Content as watched, or as not watched. */
export interface WatchedMark {
  scope: api.WatchedScope;
  isWatched: boolean;
}

/** Returns the key of the mutations that mark the Content, to find those still saving. */
function markWatchedKey(contentId: string) {
  return ['markWatched', contentId] as const;
}

/** Returns the mutation that marks a Content as watched or not, then reloads what shows it. */
export function markWatchedMutation(contentId: string) {
  return mutationOptions({
    mutationKey: markWatchedKey(contentId),
    // One at a time, so that the User's last press is the last one saved
    scope: {id: markWatchedKey(contentId).join('/')},
    mutationFn: async ({scope, isWatched}: WatchedMark) => {
      await api.markWatched({
        // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
        path: {content_id: contentId},
        body: {is_watched: isWatched, scope},
        // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
        throwOnError: true,
      });
    },
    // Saving until what shows it has reloaded, so the mark doesn't go back in between
    onSuccess: async (_result, _mark, _onMutateResult, {client}) => {
      await reloadWatchProgress(client, contentId);
    },
  });
}

/** Reloads what shows the User's progress in the Content. */
async function reloadWatchProgress(queryClient: QueryClient, contentId: string): Promise<void> {
  await Promise.all(
    queryKeysShowingWatchProgress(contentId).map(queryKey =>
      queryClient.invalidateQueries({queryKey}),
    ),
  );
}

/** Returns the marks of the Content that are still saving, in the order the User made them. */
function useSavingMarks(contentId: string): WatchedMark[] {
  return useMutationState({
    filters: {mutationKey: markWatchedKey(contentId), status: 'pending'},
    select: (mutation: Mutation<void, Error, WatchedMark>) => mutation.state.variables,
  }).filter(mark => mark !== undefined);
}

/** A Content whose progress a screen shows. */
interface WatchableContent {
  id: string;
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  content_type: api.ContentType;
}

/** The control that marks a Content, a season or an Episode as watched or not. */
export interface MarkWatched {
  /** Whether it's watched, or will be once the mark saves */
  isWatched: boolean;
  /** Its state once it's watched, "Watched", else what a press does, "Mark as watched" */
  label: string;
  /** What a press does, in full, such as "Mark season 1 as not watched" */
  actionLabel: string;
  /**
   * Marks it as watched, or as not watched once it is. Null until its state loads, and while none
   * of its Episodes is released: the control then shows as disabled
   */
  toggle: (() => void) | null;
}

/**
 * Returns the control that marks what `scope` names in a Content as watched or not: a TV Show's
 * season or Episode, or all of any Content. It changes at once, and goes back when saving fails:
 * `onFailed` then gets the message to show.
 */
export function useMarkWatched(
  content: WatchableContent,
  scope: api.WatchedScope,
  onFailed: (message: string) => void,
): MarkWatched {
  const {t} = useTranslation('core');
  const marksEpisodes = content.content_type === 'tv_show';
  const playState = useQuery(playStateQuery(content.id));
  const media = useQuery({...mediaQuery(content.id), enabled: marksEpisodes});
  const progress = useQuery({...mediaWatchProgressQuery(content.id), enabled: marksEpisodes});
  const savingMarks = useSavingMarks(content.id);
  const mark = useMutation({
    ...markWatchedMutation(content.id),
    onError: () => {
      onFailed(t($ => $.core.errors.somethingWentWrong));
    },
  });

  let isWatched: boolean | null;
  if (marksEpisodes) {
    isWatched =
      media.data && progress.data
        ? areEpisodesWatched(media.data, progress.data, scope, savingMarks)
        : null;
  } else {
    const status = playState.data?.watch_progress.status;
    isWatched = savingMarks.at(-1)?.isWatched ?? (status ? status === 'watched' : null);
  }

  return {
    isWatched: isWatched === true,
    ...useMarkLabels(content.content_type, scope, isWatched === true),
    toggle:
      isWatched === null
        ? null
        : () => {
            mark.mutate({scope, isWatched: !isWatched});
          },
  };
}

/**
 * Returns whether the User watched all the released Episodes that `scope` names, once
 * `savingMarks` are saved, or null when none is released.
 */
export function areEpisodesWatched(
  episodes: readonly api.Media[],
  progressByMedia: {[mediaId: string]: api.MediaWatchProgress},
  scope: api.WatchedScope,
  savingMarks: readonly WatchedMark[],
): boolean | null {
  const released = episodes.filter(episode => isReleased(episode) && isInScope(episode, scope));
  if (released.length === 0) {
    return null;
  }
  return released.every(episode => {
    const lastMark = savingMarks.findLast(mark => isInScope(episode, mark.scope));
    return lastMark?.isWatched ?? progressByMedia[episode.id]?.is_watched ?? false;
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

/** Returns the labels of the control that marks what `scope` names, from whether it's watched. */
function useMarkLabels(
  contentType: api.ContentType,
  scope: api.WatchedScope,
  isWatched: boolean,
): {label: string; actionLabel: string} {
  const {t} = useTranslation('core');
  const statusLabel = useWatchedLabel(contentType);

  if (contentType === 'book') {
    const markAsRead = t($ => $.core.watchProgress.markAsRead);
    return {
      label: isWatched ? statusLabel : markAsRead,
      actionLabel: isWatched ? t($ => $.core.watchProgress.markAsNotRead) : markAsRead,
    };
  }

  const markAsWatched = t($ => $.core.watchProgress.markAsWatched);
  const label = isWatched ? statusLabel : markAsWatched;
  if (scope.kind === 'group') {
    const number = scope.group_number;
    return {
      label,
      actionLabel: isWatched
        ? t($ => $.core.watchProgress.markSeasonAsNotWatched, {number})
        : t($ => $.core.watchProgress.markSeasonAsWatched, {number}),
    };
  }
  if (scope.kind === 'all' && contentType === 'tv_show') {
    return {
      label,
      actionLabel: isWatched
        ? t($ => $.core.watchProgress.markAllAsNotWatched)
        : t($ => $.core.watchProgress.markAllAsWatched),
    };
  }
  return {
    label,
    actionLabel: isWatched ? t($ => $.core.watchProgress.markAsNotWatched) : markAsWatched,
  };
}

/** Returns the label of a Content the User finished: "Watched", or "Read" for a Book. */
function useWatchedLabel(contentType: api.ContentType): string {
  const {t} = useTranslation('core');
  return contentType === 'book'
    ? t($ => $.core.watchProgress.read)
    : t($ => $.core.watchProgress.watched);
}

/** The badge on the poster of a Content the User watched, or is watching. */
export interface WatchBadge {
  isWatched: boolean;
  /** "Watched", or "Read" for a Book, or "Watching" */
  label: string;
}

/** Returns the badge of a Content's poster, or null when the User didn't start it. */
export function useWatchBadge(content: WatchableContent): WatchBadge | null {
  const {t} = useTranslation('core');
  const {data: playState} = useQuery(playStateQuery(content.id));
  const watchedLabel = useWatchedLabel(content.content_type);

  switch (playState?.watch_progress.status) {
    case 'watched':
      return {isWatched: true, label: watchedLabel};
    case 'in_progress':
      return {isWatched: false, label: t($ => $.core.watchProgress.watching)};
    case 'not_started':
    case undefined:
      return null;
  }
}
