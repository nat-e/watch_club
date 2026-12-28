/**
 * The files of a Media to download. For a video, a press on Download asks for them, then downloads
 * the only one, or opens a pop-up where the User picks among several: each app's `DownloadButton`
 * draws both, and hands the URL to a browser. For a Book, `kindles/read-book` shows them.
 */
import {mutationOptions, queryOptions, useMutation, useQuery} from '@tanstack/react-query';
import {
  apiUrl,
  type ContentType,
  type Download,
  hasCode,
  listDownloadsOptions,
  type NextMedia,
} from '@watchclub/api';
import type {TFunction} from 'i18next';
import {useTranslation} from 'react-i18next';
import {playStateQuery} from '../contents/play-state';
import {ebookFileDetails, type FileDetails, videoFileDetails} from './file-details';
import {partNames} from './part-names';

/** A Content whose page can offer Download beside its main button. */
interface DownloadableContent {
  id: string;
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  content_type: ContentType;
}

/**
 * Returns the Media that Download downloads beside the main button of the Content's page, or null
 * when it has none to offer.
 */
export function useDownloadableMediaId(content: DownloadableContent): string | null {
  const {data: playState} = useQuery(playStateQuery(content.id));
  return downloadableMediaId(content.content_type, playState?.watch_progress.next_media ?? null);
}

/**
 * Returns the one Media of a Movie or a Sports Event once it's in the Library, else null. A TV Show's
 * Episodes each have their own Download, and a Book's are in the pop-up of Read.
 */
export function downloadableMediaId(
  contentType: ContentType,
  nextMedia: NextMedia | null,
): string | null {
  switch (contentType) {
    case 'movie':
    case 'sports_event':
      return nextMedia?.is_in_library === true ? nextMedia.id : null;
    case 'tv_show':
    case 'book':
      return null;
  }
}

/**
 * Returns the query of the Media's files to download. Each press on Download asks for them afresh,
 * and the pop-up shows that answer: it only asks by itself without one, such as when a link opened it.
 */
export function downloadsQuery(mediaId: string) {
  return queryOptions({
    // biome-ignore lint/style/useNamingConvention: the API's parameters are snake_case
    ...listDownloadsOptions({path: {media_id: mediaId}}),
    // Fails at once when the device is offline, rather than download once it's back
    networkMode: 'always',
    staleTime: Number.POSITIVE_INFINITY,
  });
}

/**
 * The mutation that asks for the Media's files as the User presses Download, whatever the cache has:
 * an import can change them. It changes nothing on the server, but what follows a mutation doesn't
 * run once the button that sent it is gone.
 */
export const askDownloadsMutation = mutationOptions({
  mutationFn: (mediaId: string, {client}) =>
    client.fetchQuery({...downloadsQuery(mediaId), staleTime: 0, retry: false}),
  networkMode: 'always',
});

/** The moves that a press on Download leaves to the app. */
interface DownloadPressMoves {
  /** Has a browser download the file at the whole URL */
  startDownload: (url: string) => void;
  /** Opens the pop-up of the video's files, which downloads nothing until the User presses one */
  chooseFile: (mediaId: string) => void;
  /** Gets the message to show when nothing downloads */
  onFailed: (message: string) => void;
}

/** A press on Download, as a button shows it. */
export interface DownloadPress {
  press: () => void;
  /** Whether it's asking for the files: another press then does nothing */
  isLoading: boolean;
}

/** Returns the press that downloads the video, once its User picked a file if it has several. */
export function useDownloadPress(
  mediaId: string,
  {startDownload, chooseFile, onFailed}: DownloadPressMoves,
): DownloadPress {
  const {t} = useTranslation('core');
  const {mutate, isPending} = useMutation(askDownloadsMutation);

  return {
    press: () => {
      if (isPending) {
        return;
      }
      // Its callbacks don't run once the button is gone: nothing opens over the User's next page
      mutate(mediaId, {
        onSuccess: ([first, ...others]) => {
          if (first !== undefined && others.length === 0) {
            startDownload(apiUrl(first.download_url));
          } else {
            chooseFile(mediaId);
          }
        },
        onError: error => {
          onFailed(downloadFailureMessage(error, t));
        },
      });
    },
    isLoading: isPending,
  };
}

/** A file to download, as a pop-up offers it. */
export interface DownloadOption extends FileDetails {
  mediaFileId: string;
  /** The Parts it holds, such as "Prelims, Part 2", or empty when every file holds the same one */
  partNames: string;
  /** The whole URL that downloads it */
  url: string;
}

/** The choice between the files of a video, as the pop-up shows it. */
export type DownloadChoice =
  | {status: 'loading'}
  /** The pop-up opened without the answer to a press, and asking for them failed */
  | {status: 'failed'; message: string; retry: () => void}
  | {status: 'ready'; options: DownloadOption[]};

/** Returns the choice between the files of the video, from the answer to the last press on Download. */
export function useDownloadChoice(mediaId: string): DownloadChoice {
  const {t, i18n} = useTranslation('core');
  const {data: downloads, error, refetch} = useQuery(downloadsQuery(mediaId));

  if (downloads === undefined) {
    return error === null
      ? {status: 'loading'}
      : {
          status: 'failed',
          message: downloadFailureMessage(error, t),
          retry: () => {
            void refetch();
          },
        };
  }
  return {
    status: 'ready',
    options: downloads.map(download => downloadOption(download, i18n.language, t)),
  };
}

/** Returns a file as a pop-up offers it, in `language`, such as `fr-FR`. */
export function downloadOption(
  download: Download,
  language: string,
  t: TFunction<'core'>,
): DownloadOption {
  return {
    ...(download.kind === 'ebook'
      ? ebookFileDetails(download, language)
      : videoFileDetails(download, language)),
    mediaFileId: download.media_file_id,
    partNames: partNames(download.parts, number => t($ => $.core.player.part, {number})),
    url: apiUrl(download.download_url),
  };
}

/** Returns the message that says why nothing downloads, from the API's error. */
export function downloadFailureMessage(error: unknown, t: TFunction<'core'>): string {
  // Anything but a file we don't have is worth trying again
  return hasCode(error, 'not_in_library')
    ? t($ => $.core.downloads.notFound)
    : t($ => $.core.downloads.failed);
}
