/**
 * The play state: whether the User can play a Content, how far they got in it and what they watch
 * next, which its Play or Request button and its poster show in both apps.
 */
import {AsyncBatcher} from '@tanstack/pacer';
import {type QueryClient, queryOptions} from '@tanstack/react-query';
import * as api from '@watchclub/api';
import {useTranslation} from 'react-i18next';
import {episodeCode} from './media';

/**
 * The most Contents one call asks about, under the limit the API's document gives `content_ids`:
 * it keeps the URL around 2.4 kB, and splits a burst, such as a page of posters, into calls of the
 * same size.
 */
export const MAX_CONTENTS_PER_CALL = 50;

/**
 * Returns the query of a Content's play state. Each Content has its own query, and the buttons and
 * posters that ask in the same tick share one call to the API.
 */
export function playStateQuery(contentId: string) {
  return queryOptions({
    queryKey: ['playState', contentId] as const,
    // The call is shared: a screen the User leaves doesn't cancel what the others wait for
    queryFn: ({client}) =>
      new Promise<api.PlayState>((resolve, reject) => {
        void getClientPlayStateBatcher(client).addItem({contentId, resolve, reject});
      }),
  });
}

/** A Content that a Play button names. */
interface PlayableContent {
  title: string;
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  content_type: api.ContentType;
}

/** The names of a Content's main action once it's in the Library. */
export interface PlayLabels {
  /** The code of the Episode the action plays, such as "S01E04", or null when it isn't an Episode */
  episode: string | null;
  /**
   * The action: "Play", or "Play S01E04" for a TV Show, "Resume" in place of "Play" when the User
   * stopped in the middle, or "Read" for a Book
   */
  label: string;
  /** The action and the Content's title, for a button that shows only its icon */
  labelWithTitle: string;
}

/** Returns the names of the button that plays `nextMedia`, which the User watches next. */
export function usePlayLabels(
  {title, content_type}: PlayableContent,
  nextMedia: api.NextMedia | null,
): PlayLabels {
  const {t} = useTranslation('core');
  if (content_type === 'book') {
    return {
      episode: null,
      label: t($ => $.core.contents.read),
      labelWithTitle: t($ => $.core.contents.readContent, {title}),
    };
  }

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
