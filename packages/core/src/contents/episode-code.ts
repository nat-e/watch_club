/**
 * The codes of TV Show Episodes. In a file of its own, as the TV's code bundles it, without React.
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
  return `S${twoDigits(episode.group_number)}E${twoDigits(episode.number_in_group)}`;
}

/**
 * Returns the code of the TV Show Episodes that a video holds, in watching order, such as "S01E02",
 * or "S01E03–E04" for two. Null for the one Media of another Content.
 */
export function episodesCode(episodes: readonly EpisodeNumbers[]): string | null {
  const [first] = episodes;
  // Not `at`, which the browsers of old TVs don't have
  const last = episodes[episodes.length - 1];
  if (!first || !last || first.number_in_group === null) {
    return null;
  }

  const firstCode = episodeCode(first);
  if (episodes.length === 1) {
    return firstCode;
  }
  const lastCode =
    first.group_number === last.group_number
      ? `E${twoDigits(last.number_in_group)}`
      : episodeCode(last);
  return `${firstCode}–${lastCode}`;
}

function twoDigits(number: number | null): string {
  return String(number ?? 0).padStart(2, '0');
}
