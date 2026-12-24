/**
 * The titles of what plays, which the Player, the Remote and the TV show. The TV's code bundles
 * them, so they do without React and i18next: each caller says "Part 2" in the User's language.
 */
import type {PlaybackMedia, PlaybackPart} from '@watchclub/api';
import {episodesCode} from '../contents/episode-code';

/** Returns the names of the Parts a Media File holds, in watching order, such as "Prelims, Part 2". */
export function partNames(
  parts: readonly PlaybackPart[],
  numberedPart: (number: number) => string,
): string {
  // i18next-instrument-ignore: a separator, the same in every language
  return parts.map(part => part.name ?? numberedPart(part.number)).join(', ');
}

/**
 * Returns the line under the Content's title, for a Media File that holds these Media: the code of
 * its TV Show Episodes and the Parts to name, such as "S06E15 · Part 2" or "S01E03–E04", or null for
 * a Movie in one file, which has neither.
 */
export function mediaSubtitle(
  media: readonly PlaybackMedia[],
  partsToName: readonly PlaybackPart[],
  numberedPart: (number: number) => string,
): string | null {
  const names = [
    episodesCode(media),
    partsToName.length > 0 ? partNames(partsToName, numberedPart) : null,
  ].filter(name => name !== null);
  // i18next-instrument-ignore: a separator, the same in every language
  return names.length === 0 ? null : names.join(' · ');
}
