/**
 * The titles of what plays, which the Player, the Remote and the TV show. The TV's code bundles
 * them, so they do without React and i18next: each caller says "Part 2" in the User's language.
 */
import type {PlaybackMedia, PlaybackPart} from '@watchclub/api';
import {episodeCode} from '../contents/episode-code';

/** Returns the names of the Parts a Media File holds, in watching order, such as "Prelims, Part 2". */
export function partNames(
  parts: readonly PlaybackPart[],
  numberedPart: (number: number) => string,
): string {
  // i18next-instrument-ignore: a separator, the same in every language
  return parts.map(part => part.name ?? numberedPart(part.number)).join(', ');
}

/**
 * Returns the line under the Content's title: the TV Show Episode's code and the Parts to name, such
 * as "S06E15 · Part 2", or null for a Movie in one file, which has neither.
 */
export function mediaSubtitle(
  media: PlaybackMedia,
  partsToName: readonly PlaybackPart[],
  numberedPart: (number: number) => string,
): string | null {
  const names: string[] = [];
  if (media.number_in_group !== null) {
    names.push(episodeCode(media));
  }
  if (partsToName.length > 0) {
    names.push(partNames(partsToName, numberedPart));
  }
  // i18next-instrument-ignore: a separator, the same in every language
  return names.length === 0 ? null : names.join(' · ');
}
