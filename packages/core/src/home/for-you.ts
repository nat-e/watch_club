/**
 * For You on Home: what was addressed to the User lately, as both apps show it. That's what other
 * Users recommended to them or shared with them, and their Completed Content Requests.
 */
import {type QueryClient, queryOptions, useQuery} from '@tanstack/react-query';
import * as api from '@watchclub/api';
import type {TFunction} from 'i18next';
import {useTranslation} from 'react-i18next';
import {useCurrentUser} from '../accounts/current-user';
import {useRecommendedBy} from '../conversations/words';
import {formatRelativeTime} from '../l10n';
import {useContentCounts, usePlaylistName} from '../playlists/words';

/** The query of the User's For You, the newest first. */
export const forYouQuery = queryOptions(api.listForYouOptions());

/**
 * Reloads For You, as when Home comes back into view in the mobile app, whose tabs stay loaded
 * rather than opening again.
 */
export async function reloadForYou(queryClient: QueryClient): Promise<void> {
  await queryClient.invalidateQueries({queryKey: forYouQuery.queryKey});
}

/** The page or screen a card of For You opens. */
export type ForYouTarget =
  | {kind: 'conversation'; conversationId: string}
  | {kind: 'content'; content: api.ExternalContentId}
  | {kind: 'playlist'; playlistId: string};

/** Something addressed to the User, as Home shows it. */
export interface ForYouCard {
  /** The card's ID, unique among the cards */
  id: string;
  /** The page or screen it opens, which also decides its icon */
  target: ForYouTarget;
  /** The Content's title, or the Playlist's name */
  title: string;
  poster: api.Image | null;
  /** The reason it's for the User, such as "Recommended by remy" */
  reason: string;
  /**
   * The recommendation's text, when the Content Request completed, or what the Playlist holds. Null
   * for a recommendation without text
   */
  details: string | null;
}

/** The User's For You, as Home shows it. */
export interface ForYou {
  /** The progress of loading it: it loads when Home opens */
  status: 'loading' | 'failed' | 'done';
  /** The newest first */
  cards: ForYouCard[];
  /** Loads it again, after it failed */
  retry: () => void;
}

/** Returns the User's For You. */
export function useForYou(): ForYou {
  const forYou = useQuery(forYouQuery);
  const forYouCard = useForYouCard();
  return {
    status: forYou.data ? 'done' : forYou.isError ? 'failed' : 'loading',
    cards: forYou.data?.map(item => forYouCard(item)) ?? [],
    retry: () => {
      void forYou.refetch();
    },
  };
}

/** Returns a function that words an item of For You as its card. */
function useForYouCard(): (item: api.ForYouItem) => ForYouCard {
  const {t, i18n} = useTranslation('core');
  const user = useCurrentUser();
  const recommendedBy = useRecommendedBy();
  const playlistName = usePlaylistName();
  const contentCounts = useContentCounts();

  return item => {
    switch (item.kind) {
      case 'recommendation':
        return {
          id: item.conversation_id,
          target: {kind: 'conversation', conversationId: item.conversation_id},
          title: item.title,
          poster: item.poster,
          reason: recommendedBy(item.recommended_by, user.id),
          details:
            item.text === null ? null : t($ => $.core.conversations.quote, {text: item.text}),
        };
      case 'completed_request':
        return {
          id: item.content.id,
          target: {kind: 'content', content: item.content},
          title: item.content.title,
          poster: item.content.poster,
          reason: completedRequestReason(item.content.content_type, t),
          details: formatRelativeTime(item.completed_at, i18n.language),
        };
      case 'shared_playlist':
        return {
          id: item.id,
          target: {kind: 'playlist', playlistId: item.id},
          title: playlistName(item),
          poster: item.poster,
          reason: t($ => $.core.home.sharedBy, {name: item.owner.username}),
          details: contentCounts(item.content_counts),
        };
    }
  };
}

/** Returns the reason a Completed Content Request shows, such as "Your movie is ready". */
export function completedRequestReason(contentType: api.ContentType, t: TFunction<'core'>): string {
  switch (contentType) {
    case 'movie':
      return t($ => $.core.home.requestReady, {context: 'movie'});
    case 'tv_show':
      return t($ => $.core.home.requestReady, {context: 'tvShow'});
    case 'sports_event':
      return t($ => $.core.home.requestReady, {context: 'sportsEvent'});
    case 'book':
      return t($ => $.core.home.requestReady, {context: 'book'});
  }
}
