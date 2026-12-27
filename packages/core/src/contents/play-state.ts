/**
 * The play state: whether the User can play a Content, or download it for a Book, how far they got in it and what they watch
 * next, which its main button and its poster show in both apps.
 */
import {AsyncBatcher} from '@tanstack/pacer';
import {type QueryClient, queryOptions, useQuery} from '@tanstack/react-query';
import type {Screen} from '@watchclub/api';
import * as api from '@watchclub/api';
import type {TFunction} from 'i18next';
import {useTranslation} from 'react-i18next';
import {useActiveScreen} from '../playback-sessions/playback-session';
import {episodeCode} from './episode-code';

/**
 * The most Contents one call asks about, under the limit the API's document gives `content_ids`:
 * it keeps the URL around 2.4 kB, and splits a burst, such as a page of posters, into calls of the
 * same size.
 */
export const MAX_CONTENTS_PER_CALL = 50;

/** The start of the key of every Content's play state, which reloads them all. */
export const PLAY_STATES_QUERY_KEY = ['playState'] as const;

/**
 * Returns the query of a Content's play state. Each Content has its own query, and the buttons and
 * posters that ask in the same tick share one call to the API.
 */
export function playStateQuery(contentId: string) {
  return queryOptions({
    queryKey: [...PLAY_STATES_QUERY_KEY, contentId] as const,
    // The call is shared: a screen the User leaves doesn't cancel what the others wait for
    queryFn: ({client}) =>
      new Promise<api.PlayState>((resolve, reject) => {
        void getClientPlayStateBatcher(client).addItem({contentId, resolve, reject});
      }),
  });
}

/** A Content that a Play or Download button names. */
export interface PlayableContent {
  id: string;
  title: string;
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  content_type: api.ContentType;
}

/** The names of a Content's main action once it's in the Library. */
interface PlayLabels {
  /** The code of the Episode the action plays, such as "S01E04", or null when it isn't an Episode */
  episode: string | null;
  /**
   * The action: "Play", or "Play S01E04" for a TV Show, "Resume" in place of "Play" when the User
   * stopped in the middle, each with "on iPhone" while that Screen is connected
   */
  label: string;
  /** The action and the Content's title, for a button that shows only its icon */
  labelWithTitle: string;
}

/** Returns the label of a button that plays a video already chosen: "Play", or "Play on iPhone". */
export function usePlayLabel(): string {
  const {t} = useTranslation('core');
  const activeScreen = useActiveScreen();
  const context = activeScreen === null ? undefined : 'onScreen';
  return t($ => $.core.contents.play, {context, screen: activeScreen?.name});
}

/** What a Content's main button offers once it's in the Library. */
export type LibraryOffer = PlayOffer | DownloadOffer;

/** Play the Content. */
export interface PlayOffer extends PlayLabels {
  kind: 'play';
  /**
   * The Media that a press plays: what the User watches next. Null when it isn't in the Library, so
   * the button shows as disabled.
   */
  mediaId: string | null;
  /** The reason Play can't open the Media, which isn't in the Library, or null when it can */
  disabledReason: string | null;
}

/** Download a Book, as the apps can't open one. */
export interface DownloadOffer {
  kind: 'download';
  /** The action, "Download" */
  label: string;
  /** The action and the Book's title, for a button that shows only its icon */
  labelWithTitle: string;
  /**
   * The Ebook that a press downloads. Null when it isn't in the Library, so the button shows as
   * disabled.
   */
  mediaId: string | null;
  /** The reason it's disabled, always null: the apps give none for a missing Ebook */
  disabledReason: null;
}

/**
 * Returns the offer of the main button of a Content in the Library: Download for a Book, or Play for
 * another, which plays `nextMedia`.
 */
export function useLibraryOffer(
  content: PlayableContent,
  nextMedia: api.NextMedia | null,
): LibraryOffer {
  const {t} = useTranslation('core');
  const activeScreen = useActiveScreen();
  return buildLibraryOffer(content, nextMedia, activeScreen, t);
}

/** Returns the offer of the button that plays `nextMedia`, which the User watches next. */
export function usePlayOffer(content: PlayableContent, nextMedia: api.NextMedia | null): PlayOffer {
  const {t} = useTranslation('core');
  const activeScreen = useActiveScreen();
  return buildPlayOffer(content, nextMedia, activeScreen, t);
}

/**
 * Returns Play once what the User watches next in the Content is in the Library, or Download once a
 * Book is. Null until then, such as for a TV Show whose first Episodes are still on the way.
 */
export function useReadyOffer(content: PlayableContent): LibraryOffer | null {
  const {data: playState} = useQuery(playStateQuery(content.id));
  const offer = useLibraryOffer(content, playState?.watch_progress.next_media ?? null);
  return offer.mediaId === null ? null : offer;
}

/**
 * Returns the offer of a Content in the Library: Download for a Book, or Play for another, on the
 * connected Screen if any.
 */
export function buildLibraryOffer(
  content: PlayableContent,
  nextMedia: api.NextMedia | null,
  activeScreen: Screen | null,
  t: TFunction<'core'>,
): LibraryOffer {
  return content.content_type === 'book'
    ? buildDownloadOffer(content, nextMedia, t)
    : buildPlayOffer(content, nextMedia, activeScreen, t);
}

/** Returns the offer of the button that downloads the Book, whose `nextMedia` is its Ebook. */
function buildDownloadOffer(
  {title}: PlayableContent,
  nextMedia: api.NextMedia | null,
  t: TFunction<'core'>,
): DownloadOffer {
  return {
    kind: 'download',
    label: t($ => $.core.downloads.download),
    labelWithTitle: t($ => $.core.downloads.downloadContent, {title}),
    mediaId: nextMedia?.is_in_library === true ? nextMedia.id : null,
    disabledReason: null,
  };
}

/** Returns the offer of the button that plays `nextMedia`, on the connected Screen if any. */
function buildPlayOffer(
  content: PlayableContent,
  nextMedia: api.NextMedia | null,
  activeScreen: Screen | null,
  t: TFunction<'core'>,
): PlayOffer {
  const labels = playLabels(content, nextMedia, activeScreen, t);
  const isInLibrary = nextMedia?.is_in_library === true;
  return {
    kind: 'play',
    ...labels,
    mediaId: isInLibrary ? nextMedia.id : null,
    disabledReason:
      nextMedia === null || isInLibrary
        ? null
        : missingMessage(content.content_type, labels.episode, t),
  };
}

/**
 * Returns the message that says the Library misses an Episode, such as "S01E04", or without one, a
 * Movie or a Sports Event, whose file was removed.
 */
function missingMessage(
  contentType: api.ContentType,
  episode: string | null,
  t: TFunction<'core'>,
): string {
  if (episode !== null) {
    return t($ => $.core.contents.episodeMissing, {episode});
  }
  return contentType === 'sports_event'
    ? t($ => $.core.contents.contentMissing, {context: 'sportsEvent'})
    : t($ => $.core.contents.contentMissing, {context: 'movie'});
}

/** Returns the names of the button that plays `nextMedia`, which the User watches next. */
function playLabels(
  {title}: PlayableContent,
  nextMedia: api.NextMedia | null,
  activeScreen: Screen | null,
  t: TFunction<'core'>,
): PlayLabels {
  const context = activeScreen === null ? undefined : 'onScreen';
  const screen = activeScreen?.name;
  const canResume = nextMedia?.can_resume === true;
  if (nextMedia && nextMedia.number_in_group !== null) {
    const episode = episodeCode(nextMedia);
    return canResume
      ? {
          episode,
          label: t($ => $.core.contents.resumeEpisode, {context, screen, episode}),
          labelWithTitle: t($ => $.core.contents.resumeEpisodeOfContent, {
            context,
            screen,
            episode,
            title,
          }),
        }
      : {
          episode,
          label: t($ => $.core.contents.playNextEpisode, {context, screen, episode}),
          labelWithTitle: t($ => $.core.contents.playEpisodeOfContent, {
            context,
            screen,
            episode,
            title,
          }),
        };
  }
  return canResume
    ? {
        episode: null,
        label: t($ => $.core.contents.resume, {context, screen}),
        labelWithTitle: t($ => $.core.contents.resumeContent, {context, screen, title}),
      }
    : {
        episode: null,
        label: t($ => $.core.contents.play, {context, screen}),
        labelWithTitle: t($ => $.core.contents.playContent, {context, screen, title}),
      };
}

/** One wait for a Content's play state, which its batch's answer ends. */
interface PlayStateRequest {
  contentId: string;
  resolve: (playState: api.PlayState) => void;
  reject: (error: Error) => void;
}

/**
 * The batcher of each query client, so that a batch never outlives the client that started it,
 * such as over a sign-out.
 */
const PLAY_STATE_BATCHERS = new WeakMap<QueryClient, AsyncBatcher<PlayStateRequest>>();

/** Returns the client's batcher, which asks the API about the Contents of one tick in one call. */
function getClientPlayStateBatcher(queryClient: QueryClient): AsyncBatcher<PlayStateRequest> {
  const batcher = PLAY_STATE_BATCHERS.get(queryClient) ?? createPlayStateBatcher();
  PLAY_STATE_BATCHERS.set(queryClient, batcher);
  return batcher;
}

/**
 * Returns a batcher that asks the API about the Contents of one tick in one call, and hands each
 * request its own answer, or the call's failure.
 */
function createPlayStateBatcher(): AsyncBatcher<PlayStateRequest> {
  return new AsyncBatcher<PlayStateRequest>(
    async requests => {
      const {data: playStateByContent} = await api.getPlayStateByContent({
        // biome-ignore lint/style/useNamingConvention: the API's parameters are snake_case
        query: {content_ids: requests.map(request => request.contentId)},
        throwOnError: true,
      });
      return playStateByContent;
    },
    {
      maxSize: MAX_CONTENTS_PER_CALL,
      // The same tick: the batch is what the screen asked for while it rendered
      wait: 0,
      onSuccess: (playStateByContent: api.GetPlayStateByContentResponse, requests) => {
        for (const request of requests) {
          const playState = playStateByContent[request.contentId];
          if (playState) {
            request.resolve(playState);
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
