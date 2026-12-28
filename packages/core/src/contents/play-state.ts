/**
 * The play state: whether the User can play a Content, or read it for a Book, how far they got in it
 * and what they watch next, which its main button and its poster show in both apps.
 */
import {AsyncBatcher} from '@tanstack/pacer';
import {type QueryClient, queryOptions, useQuery} from '@tanstack/react-query';
import * as api from '@watchclub/api';
import type {TFunction} from 'i18next';
import {useTranslation} from 'react-i18next';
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

/** A Content that a Play or Read button names. */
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
   * stopped in the middle
   */
  label: string;
  /** The action and the Content's title, for a button that shows only its icon */
  labelWithTitle: string;
}

/** What a Content's main button offers once it's in the Library. */
export type LibraryOffer = PlayOffer | ReadOffer;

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

/** Read a Book, on a Kindle or in another app, as the apps can't open one. */
export interface ReadOffer {
  kind: 'read';
  /** The Book's title, which the pop-up has */
  title: string;
  /** The action, "Read" */
  label: string;
  /** The action and the Book's title, for a button that shows only its icon */
  labelWithTitle: string;
  /**
   * The Ebook whose files a press shows. Null when it isn't in the Library, so the button shows as
   * disabled.
   */
  mediaId: string | null;
  /** The reason it's disabled, always null: the apps give none for a missing Ebook */
  disabledReason: null;
}

/**
 * Returns the offer of the main button of a Content in the Library: Read for a Book, or Play for
 * another, which plays `nextMedia`.
 */
export function useLibraryOffer(
  content: PlayableContent,
  nextMedia: api.NextMedia | null,
): LibraryOffer {
  const {t} = useTranslation('core');
  return buildLibraryOffer(content, nextMedia, t);
}

/** Returns the offer of the button that plays `nextMedia`, which the User watches next. */
export function usePlayOffer(content: PlayableContent, nextMedia: api.NextMedia | null): PlayOffer {
  const {t} = useTranslation('core');
  return buildPlayOffer(content, nextMedia, t);
}

/**
 * Returns Play once what the User watches next in the Content is in the Library, or Read once a Book
 * is. Null until then, such as for a TV Show whose first Episodes are still on the way.
 */
export function useReadyOffer(content: PlayableContent): LibraryOffer | null {
  const {data: playState} = useQuery(playStateQuery(content.id));
  const offer = useLibraryOffer(content, playState?.watch_progress.next_media ?? null);
  return offer.mediaId === null ? null : offer;
}

/** Returns the offer of a Content in the Library: Read for a Book, or Play for another. */
export function buildLibraryOffer(
  content: PlayableContent,
  nextMedia: api.NextMedia | null,
  t: TFunction<'core'>,
): LibraryOffer {
  return content.content_type === 'book'
    ? buildReadOffer(content, nextMedia, t)
    : buildPlayOffer(content, nextMedia, t);
}

/** Returns the offer of the button that opens the Book's files, whose `nextMedia` is its Ebook. */
function buildReadOffer(
  {title}: PlayableContent,
  nextMedia: api.NextMedia | null,
  t: TFunction<'core'>,
): ReadOffer {
  return {
    kind: 'read',
    title,
    label: t($ => $.core.read.read),
    labelWithTitle: t($ => $.core.read.readContent, {title}),
    mediaId: nextMedia?.is_in_library === true ? nextMedia.id : null,
    disabledReason: null,
  };
}

/** Returns the offer of the button that plays `nextMedia`. */
function buildPlayOffer(
  content: PlayableContent,
  nextMedia: api.NextMedia | null,
  t: TFunction<'core'>,
): PlayOffer {
  const labels = playLabels(content, nextMedia, t);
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
  t: TFunction<'core'>,
): PlayLabels {
  const canResume = nextMedia?.can_resume === true;
  if (nextMedia && nextMedia.number_in_group !== null) {
    const episode = episodeCode(nextMedia);
    return canResume
      ? {
          episode,
          label: t($ => $.core.contents.resumeEpisode, {episode}),
          labelWithTitle: t($ => $.core.contents.resumeEpisodeOfContent, {episode, title}),
        }
      : {
          episode,
          label: t($ => $.core.contents.playNextEpisode, {episode}),
          labelWithTitle: t($ => $.core.contents.playEpisodeOfContent, {episode, title}),
        };
  }
  return canResume
    ? {
        episode: null,
        label: t($ => $.core.contents.resume),
        labelWithTitle: t($ => $.core.contents.resumeContent, {title}),
      }
    : {
        episode: null,
        label: t($ => $.core.contents.play),
        labelWithTitle: t($ => $.core.contents.playContent, {title}),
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
