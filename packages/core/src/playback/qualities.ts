/**
 * The Qualities of a video: their labels, the web Player's menu of them, and telling which one a player
 * plays from the URL of its playlist. The server names them, whatever the size of their pictures.
 */
import type {QualityChoice} from '@watchclub/api';
import type {TFunction} from 'i18next';
import {definitionName} from '../library/file-details';

/** The name of a file's own video among the Qualities */
const ORIGINAL_NAME = 'original';

/** A Quality as the web Player has it, one of hls.js's levels. */
export interface StreamQualityLevel {
  /** The level's media playlist URL, such as `…/video/{track}/original.m3u8?token=…` */
  url?: string;
  /** Whether the playlist declared a video codec, so the player already verified browser support */
  hasKnownCodec: boolean;
}

/** A video rendition that the web Player can play. */
export interface VideoRendition {
  /** The player's identifier for this rendition */
  id: string;
  /** The rendition's media playlist URL, such as `…/video/{track}/original.m3u8?token=…` */
  url?: string;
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
  /** Auto first, then each Quality, the best first */
  options: QualityMenuOption[];
  /** The localized label of the active selection, such as `"Auto (720p)"` or `"Original (720p)"` */
  selectedLabel: string;
}

/** The renditions that the web Player has, and the ones that are picked and playing. */
export interface QualityMenuState {
  renditions: readonly VideoRendition[];
  /** The selected rendition's identifier, or null when Auto is selected */
  selectedId: string | null;
  /** The identifier of the rendition that plays, if known */
  activeId?: string;
}

/** Returns the label of a Quality, such as "Original (1080p)" or "720p". */
export function qualityLabel(quality: QualityChoice, t: TFunction<'core'>): string {
  if (quality.name !== ORIGINAL_NAME) {
    return quality.name;
  }
  const size = sizeName(quality);
  return size === null
    ? t($ => $.core.player.original)
    : t($ => $.core.player.originalWithSize, {size});
}

/**
 * Returns the label of Auto, such as "Auto (1080p)" from the URL of the media playlist that plays, or
 * "Auto" when it's of none of these Qualities.
 */
export function autoQualityLabel(
  qualities: readonly QualityChoice[],
  playingUrl: string | null,
  t: TFunction<'core'>,
): string {
  const playing = findQualityByUrl(qualities, playingUrl);
  const size = playing === null ? null : sizeName(playing);
  return size === null ? t($ => $.core.player.auto) : t($ => $.core.player.autoWithSize, {size});
}

/**
 * Returns the indices of the levels that re-encode an Original this browser plays, in descending order
 * so callers can pass each index directly to `hls.removeLevel(index)` without shifting earlier indices.
 *
 * The server lists both the Original and an H.264 copy in its Definition for HEVC and AV1 files so
 * devices without those decoders can still play. When the Original omits `CODECS` (such as AV1),
 * the player cannot verify browser support at manifest parse time, so its H.264 fallback stays.
 * There are none either when an older server doesn't give the Original's Definition.
 */
export function duplicateQualityIndices(
  levels: readonly StreamQualityLevel[],
  qualities: readonly QualityChoice[],
): number[] {
  const original = qualities.find(({name}) => name === ORIGINAL_NAME);
  const playsOriginal = levels.some(
    ({url, hasKnownCodec}) => hasKnownCodec && playlistName(url) === ORIGINAL_NAME,
  );
  if (original === undefined || original.definition == null || !playsOriginal) {
    return [];
  }

  const duplicateIndices: number[] = [];
  for (const [index, {url}] of levels.entries()) {
    const quality = findQualityByUrl(qualities, url);
    if (
      quality !== null &&
      quality.name !== ORIGINAL_NAME &&
      quality.definition === original.definition
    ) {
      duplicateIndices.unshift(index);
    }
  }
  return duplicateIndices;
}

/**
 * Returns the Quality menu: Auto, then the Qualities that the player has, in the server's order. Auto
 * says what plays only while it's selected.
 */
export function qualityMenu(
  qualities: readonly QualityChoice[],
  {renditions, selectedId, activeId}: QualityMenuState,
  t: TFunction<'core'>,
): QualityMenu {
  const activeUrl = renditions.find(({id}) => id === activeId)?.url ?? null;
  const urlInAuto = selectedId === null ? activeUrl : null;
  const options: QualityMenuOption[] = [
    {id: null, label: autoQualityLabel(qualities, urlInAuto, t)},
  ];

  for (const quality of qualities) {
    const rendition = renditions.find(({url}) => playlistName(url) === quality.name);
    if (rendition !== undefined) {
      options.push({id: rendition.id, label: qualityLabel(quality, t)});
    }
  }

  const selectedLabel = options.find(option => option.id === selectedId)?.label ?? '';
  return {options, selectedLabel};
}

/**
 * Returns what a media playlist plays, from its URL, which WatchClub's master playlist ends with it:
 * a track's ID for `…/audio/{track}.m3u8?token=…` and for `…/subtitles/{track}.m3u8?token=…`, and a
 * Quality's name for `…/video/{track}/720p.m3u8?token=…`. Null without a URL.
 */
export function playlistName(url?: string | null): string | null {
  const path = url?.split('?')[0];
  return path?.match(/([^/]+)\.m3u8$/)?.[1] ?? null;
}

/** Returns the one of these Qualities whose media playlist has this URL, or null without. */
function findQualityByUrl(
  qualities: readonly QualityChoice[],
  url?: string | null,
): QualityChoice | null {
  const name = playlistName(url);
  return qualities.find(quality => quality.name === name) ?? null;
}

/**
 * Returns the name of a Quality's size, such as "1080p", or null when an older server doesn't say it of
 * the Original.
 */
function sizeName({name, definition}: QualityChoice): string | null {
  if (name !== ORIGINAL_NAME) {
    return name;
  }
  // An older server leaves the field out
  return definition == null ? null : definitionName(definition);
}
