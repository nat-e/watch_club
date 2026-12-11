/**
 * Video Qualities in the web Player: dropping redundant re-encoded copies when the browser plays
 * the Original, and naming each Quality for the Quality menu.
 */

/** A video level as the HLS player reports it from the master playlist. */
export interface StreamQualityLevel {
  /** The level's media playlist URL, such as `…/video/{track}/original.m3u8?token=…` */
  url?: string;
  /** The video's height in pixels, such as 720 */
  height?: number;
}

/** Localized formatters for Quality menu labels. */
export interface QualityLabels {
  /** Label for the Original when its height is known, such as `"Original (720p)"` */
  originalWithHeight: (height: number) => string;
  /** Label for the Original when its height isn't known, such as `"Original"` */
  original: string;
  /** Label for Auto before a Quality is active, such as `"Auto"` */
  auto: string;
  /** Label for Auto while playing at a height, such as `"Auto (720p)"` */
  autoWithHeight: (height: number) => string;
}

/**
 * Returns whether a media playlist URL is the file's Original Quality. WatchClub's master playlist
 * always serves the Original at `…/original.m3u8` (with a `?token=…` query string).
 */
export function isOriginalQualityUrl(url: string): boolean {
  try {
    return new URL(url, 'http://watchclub.local').pathname.endsWith('/original.m3u8');
  } catch {
    return false;
  }
}

/**
 * Returns the indices of re-encoded levels that duplicate a playable Original's height, in
 * descending order so callers can pass each index directly to `hls.removeLevel(index)` without
 * shifting earlier indices.
 *
 * The server lists both the Original and an H.264 copy at its height for HEVC and AV1 files so
 * devices without those decoders can still play. Once hls.js has kept the Original for this
 * browser, removing the same-height H.264 copy keeps Auto on the Original and shows one option per
 * height in the Quality menu.
 */
export function duplicateQualityIndices(levels: readonly StreamQualityLevel[]): number[] {
  const original = levels.find(
    level => level.url !== undefined && isOriginalQualityUrl(level.url) && hasHeight(level.height),
  );
  if (original === undefined) {
    return [];
  }

  const indices: number[] = [];
  for (let index = levels.length - 1; index >= 0; index -= 1) {
    const level = levels[index];
    if (
      level !== undefined &&
      level !== original &&
      (level.url === undefined || !isOriginalQualityUrl(level.url)) &&
      level.height === original.height
    ) {
      indices.push(index);
    }
  }
  return indices;
}

/**
 * Returns the Quality menu label for one video level: `"Original (720p)"` for the Original, or
 * `"720p"` for a re-encoded Quality.
 */
export function formatQualityLabel(
  level: StreamQualityLevel,
  labels: Pick<QualityLabels, 'original' | 'originalWithHeight'>,
): string {
  const isOriginal = level.url !== undefined && isOriginalQualityUrl(level.url);
  if (isOriginal) {
    return hasHeight(level.height) ? labels.originalWithHeight(level.height) : labels.original;
  }
  if (hasHeight(level.height)) {
    return `${level.height}p`;
  }
  return '';
}

/**
 * Returns the Quality menu label for Auto: `"Auto (720p)"` while an active level's height is
 * known, or `"Auto"` before playback picks one. Using only the height avoids nested parentheses
 * when Auto is playing `"Original (720p)"`.
 */
export function formatAutoQualityLabel(
  labels: Pick<QualityLabels, 'auto' | 'autoWithHeight'>,
  activeHeight?: number,
): string {
  return hasHeight(activeHeight) ? labels.autoWithHeight(activeHeight) : labels.auto;
}

function hasHeight(height?: number): height is number {
  return height !== undefined && Number.isFinite(height) && height > 0;
}
