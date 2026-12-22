/**
 * Continue Watching: the Contents the User is in the middle of, as Home shows them in both apps, and
 * hiding one of them.
 */
import {mutationOptions, useMutation, useMutationState, useQuery} from '@tanstack/react-query';
import * as api from '@watchclub/api';
import {useTranslation} from 'react-i18next';
import {useFormatRuntime} from '../contents/content';
import {type PlayOffer, usePlayOffer} from '../contents/play-state';
import {continueWatchingQuery, useWatchedPercent, type WatchedPercent} from './watch-progress';

/** The key of the mutations that hide a Content, to find those still saving */
const HIDE_KEY = ['hideFromContinueWatching'] as const;

/**
 * The mutation that hides a Content from the User's Continue Watching, until they play it again,
 * then reloads Continue Watching.
 */
export const hideMutation = mutationOptions({
  mutationKey: HIDE_KEY,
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

/** What to tell the User once they hid a Content. */
export interface HideMessage {
  /** Whether the API hid it: otherwise, it's back */
  isHidden: boolean;
  /** The message to show them */
  text: string;
}

/** The User's Continue Watching, as Home shows it. */
export interface ContinueWatching {
  /** The last watched first. None until they load */
  items: api.ContinueWatchingItem[];
  /** Hides the item's Content at once, and returns what to tell the User once it's saved */
  hide: (item: api.ContinueWatchingItem) => Promise<HideMessage>;
}

/** Returns the User's Continue Watching, without the Contents they're hiding. */
export function useContinueWatching(): ContinueWatching {
  const {t} = useTranslation('core');
  const {data: items = []} = useQuery(continueWatchingQuery);
  const hideContent = useMutation(hideMutation);
  const hidingContentIds = useMutationState({
    filters: {mutationKey: HIDE_KEY, status: 'pending'},
    select: mutation => mutation.state.variables,
  });

  return {
    items: items.filter(item => !hidingContentIds.includes(item.content.id)),
    hide: async ({content}) => {
      try {
        await hideContent.mutateAsync(content.id);
      } catch {
        return {isHidden: false, text: t($ => $.core.errors.somethingWentWrong)};
      }
      return {isHidden: true, text: t($ => $.core.home.hidden, {title: content.title})};
    },
  };
}

/** What Home shows of a Content the User is in the middle of, beside its title and its picture. */
export interface ContinueWatchingCard {
  play: PlayOffer;
  /** How far they are into what they watch next, or null when they haven't started it */
  watched: WatchedPercent | null;
  /** How long is left of what they watch next, such as "42 min left", or "Not started" */
  timeLeft: string;
  /**
   * The line under the title in Up next: the Episode and the time left, such as "S01E04 · 42 min
   * left", or the reason Play is disabled
   */
  details: string;
}

/** Returns what Home shows of the item. */
export function useContinueWatchingCard({
  content,
  next_media,
  percent,
  seconds_left,
}: api.ContinueWatchingItem): ContinueWatchingCard {
  const {t} = useTranslation('core');
  const formatRuntime = useFormatRuntime();
  const play = usePlayOffer(content, next_media);
  const watched = useWatchedPercent(percent);

  // A minute at least, as a short video's end would show as "0 min left"
  const timeLeft =
    seconds_left === null
      ? t($ => $.core.home.notStarted)
      : t($ => $.core.home.timeLeft, {time: formatRuntime(Math.max(seconds_left, 60))});
  const episodeAndTimeLeft = play.episode === null ? timeLeft : `${play.episode} · ${timeLeft}`;
  return {play, watched, timeLeft, details: play.missingMessage ?? episodeAndTimeLeft};
}
