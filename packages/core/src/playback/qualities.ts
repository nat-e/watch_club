/**
 * Video Qualities in the web Player: dropping redundant re-encoded copies when the browser has
 * verified the Original's codec, and building the ordered, labeled Quality menu.
 */

/** A video level from the HLS master playlist, for deduplicating re-encoded copies. */
export interface StreamQualityLevel {
  /** The level's media playlist URL, such as `…/video/{track}/original.m3u8?token=…` */
  url?: string;
  /** The video's height in pixels, such as 720 */
  height?: number;
  /** Whether the playlist declared a video codec, so the player already verified browser support */
  hasKnownCodec: boolean;
}

/** A video rendition shown in the Quality menu. */
export interface QualityLevel {
  /** The player's identifier for this rendition */
  id: string;
  /** The rendition's media playlist URL, such as `…/video/{track}/original.m3u8?token=…` */
  url?: string;
  /** The video's height in pixels, such as 720 */
  height?: number;
  /** The rendition's peak bandwidth in bits per second, used to break ties at the same height */
  bitrate?: number;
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

/** One selectable option in the Quality menu. */
export interface QualityMenuOption {
  /** The rendition's identifier, or null for Auto */
  id: string | null;
  /** The localized label shown for this option */
  label: string;
}

/** The ordered options and active selection label of the Quality menu. */
export interface QualityMenu {
  /** Auto first, followed by each Quality from highest height to lowest */
  options: QualityMenuOption[];
  /** The localized label of the active selection, such as `"Auto (720p)"` or `"Original (720p)"` */
  selectedLabel: string;
}

/** Current selection and localized labels used to build the Quality menu. */
export interface QualityMenuState {
  /** The selected rendition's identifier, or null when Auto is selected */
  selectedId: string | null;
  /** The height in pixels of the rendition currently playing, if known */
  activeHeight?: number;
  /** Localized formatters for Auto and Original labels */
  labels: QualityLabels;
}

/**
 * Returns the indices of re-encoded levels that duplicate a verified-playable Original's height,
 * in descending order so callers can pass each index directly to `hls.removeLevel(index)` without
 * shifting earlier indices.
 *
 * The server lists both the Original and an H.264 copy at its height for HEVC and AV1 files so
 * devices without those decoders can still play. When the Original omits `CODECS` (such as AV1),
 * the player cannot verify browser support at manifest parse time, so its H.264 fallback stays.
 */
export function duplicateQualityIndices(levels: readonly StreamQualityLevel[]): number[] {
  const original = levels.find(
    level =>
      level.hasKnownCodec &&
      level.url !== undefined &&
      isOriginalQualityUrl(level.url) &&
      hasHeight(level.height),
  );
  if (original === undefined) {
    return [];
  }

  const duplicateIndices: number[] = [];
  for (let index = levels.length - 1; index >= 0; index -= 1) {
    const level = levels[index];
    if (
      level !== undefined &&
      level !== original &&
      (level.url === undefined || !isOriginalQualityUrl(level.url)) &&
      level.height === original.height
    ) {
      duplicateIndices.push(index);
    }
  }
  return duplicateIndices;
}

/**
 * Returns the Quality menu options ordered with Auto first, then highest height to lowest (with
 * the Original ahead of any same-height level and higher bitrates first on a tie), along with the
 * active selection's label. Auto appends the active height only while Auto is selected.
 */
export function qualityMenu(
  levels: readonly QualityLevel[],
  {selectedId, activeHeight, labels}: QualityMenuState,
): QualityMenu {
  const sortedLevels = [...levels].sort((left, right) => {
    const heightDiff = (right.height ?? 0) - (left.height ?? 0);
    if (heightDiff !== 0) {
      return heightDiff;
    }

    const leftIsOriginal = left.url !== undefined && isOriginalQualityUrl(left.url);
    const rightIsOriginal = right.url !== undefined && isOriginalQualityUrl(right.url);
    if (leftIsOriginal !== rightIsOriginal) {
      return rightIsOriginal ? 1 : -1;
    }

    return (right.bitrate ?? 0) - (left.bitrate ?? 0);
  });

  // Using only the active height avoids nested parentheses when Auto plays `"Original (720p)"`
  const autoLabel =
    selectedId === null && hasHeight(activeHeight)
      ? labels.autoWithHeight(activeHeight)
      : labels.auto;

  const options: QualityMenuOption[] = [
    {id: null, label: autoLabel},
    ...sortedLevels.map(level => ({
      id: level.id,
      label: formatLevelLabel(level, labels),
    })),
  ];

  const selectedLabel = options.find(option => option.id === selectedId)?.label ?? '';
  return {options, selectedLabel};
}

/**
 * Returns whether a media playlist URL is the file's Original Quality. WatchClub's master playlist
 * always serves the Original at `…/original.m3u8` (with a `?token=…` query string).
 */
function isOriginalQualityUrl(url: string): boolean {
  try {
    return new URL(url, 'http://watchclub.local').pathname.endsWith('/original.m3u8');
  } catch {
    return false;
  }
}

function formatLevelLabel(level: QualityLevel, labels: QualityLabels): string {
  if (level.url !== undefined && isOriginalQualityUrl(level.url)) {
    return hasHeight(level.height) ? labels.originalWithHeight(level.height) : labels.original;
  }
  if (hasHeight(level.height)) {
    return `${level.height}p`;
  }
  return '';
}

function hasHeight(height?: number): height is number {
  return height !== undefined && Number.isFinite(height) && height > 0;
}
