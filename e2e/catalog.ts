/** The parts of the dev catalog that several flows watch. */
import type {EpisodeRef} from './api.ts';
import type {SearchedContent} from './fixtures.ts';

/**
 * A TV Show. Its Episodes 2 and 3–4, which are one file, are in SD and in 720p, its Episode 8 is in SD
 * alone, and its Episode 7 is missing.
 */
export const TV_SHOW: SearchedContent = {
  title: 'BBS: The Documentary',
  contentType: 'TV show',
  year: 2005,
};

/** Returns an Episode of season 1 of the TV Show. */
export function tvShowEpisode(episodeNumber: number): EpisodeRef {
  return {tvShowTmdbId: '84836', episodeNumber};
}
