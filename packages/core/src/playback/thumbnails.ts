/**
 * The Thumbnails of a video, which the seek bars of the Player and the Remote show at the position the
 * User points or drags to. The API sends them in sheets, and each app cuts them out as it draws them.
 */
import {useQuery} from '@tanstack/react-query';
import {getThumbnailsOptions, type Thumbnails} from '@watchclub/api';
import {absoluteStreamUrl} from './stream-url';

/** A Thumbnail: a rectangle of a sheet, for a stretch of the video. Video.js reads this shape too. */
export interface Thumbnail {
  /** Its sheet's */
  url: string;
  /** In seconds, as `endTime` */
  startTime: number;
  endTime: number;
  /** In pixels, as every size here */
  width: number;
  height: number;
  /** Its top left corner in its sheet */
  coords: {x: number; y: number};
  /** The size of its sheet, to scale it by */
  sheetWidth: number;
  sheetHeight: number;
}

/** The Thumbnails while there are none: the same array each time, so that nothing draws again */
const NO_THUMBNAILS: Thumbnail[] = [];

/**
 * Returns the Media File's Thumbnails in order: none while they load, or until the server made them.
 * Once it has them, it never asks again: other URLs would load the same sheets again.
 */
export function useThumbnails(mediaFileId?: string): Thumbnail[] {
  const {data} = useQuery({
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    ...getThumbnailsOptions({path: {media_file_id: mediaFileId ?? ''}}),
    enabled: mediaFileId !== undefined,
    // Not even when the changes stream opens again, which reloads every other query
    staleTime: ({state}) => (state.data ? 'static' : 0),
    select: listThumbnails,
  });
  return data ?? NO_THUMBNAILS;
}

/** Returns the Thumbnail at the position in the video, the last one past its end, if there are any. */
export function thumbnailAt(thumbnails: Thumbnail[], seconds: number): Thumbnail | undefined {
  return thumbnails.findLast(({startTime}) => startTime <= seconds) ?? thumbnails[0];
}

/** Returns the Thumbnails of the API's sheets, in order: none when the server made none yet. */
export function listThumbnails(answer: Thumbnails | null): Thumbnail[] {
  if (answer === null) {
    return NO_THUMBNAILS;
  }

  const {sheet_urls: sheetUrls, interval_seconds: interval, columns, rows, width, height} = answer;
  const countPerSheet = columns * rows;
  return sheetUrls.flatMap((sheetUrl, sheet) => {
    const url = absoluteStreamUrl(sheetUrl);
    return Array.from({length: countPerSheet}, (_, index) => {
      const startTime = (sheet * countPerSheet + index) * interval;
      return {
        url,
        startTime,
        endTime: startTime + interval,
        width,
        height,
        coords: {x: (index % columns) * width, y: Math.floor(index / columns) * height},
        sheetWidth: columns * width,
        sheetHeight: rows * height,
      };
    });
  });
}
