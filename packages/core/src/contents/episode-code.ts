/**
 * The code of a TV Show Episode. In a file of its own, as the TV's code bundles it, without React.
 */

/** A TV Show Episode's season and number, as the Media that the API sends have them. */
interface EpisodeNumbers {
  // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
  group_number: number | null;
  number_in_group: number | null;
  // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
}

/** Returns a TV Show Episode's season and number, such as "S01E02". */
export function episodeCode(episode: EpisodeNumbers): string {
  const twoDigits = (number: number | null) => String(number ?? 0).padStart(2, '0');
  return `S${twoDigits(episode.group_number)}E${twoDigits(episode.number_in_group)}`;
}
