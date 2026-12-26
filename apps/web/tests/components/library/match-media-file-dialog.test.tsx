import {QueryClientProvider} from '@tanstack/react-query';
import type {MediaFile} from '@watchclub/api';
import {searchQuery} from '@watchclub/core/contents/search';
import {useMatchSearch} from '@watchclub/core/library/media-files';
import {createQueryClient} from '@watchclub/core/query-client';
import {renderToStaticMarkup} from 'react-dom/server';
import {describe, expect, it} from 'vitest';

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
const UNMATCHED_FILE: MediaFile = {
  id: 'file-1',
  source_id: 'source-1',
  media_type: 'movie',
  path: 'Example.Movie.(2001).[1080p].mkv',
  size: 4_200_000_000,
  format: 'matroska,webm',
  duration_seconds: 7200,
  bit_rate: 4_666_666,
  definition: '1080p',
  added_at: '2026-12-26T09:00:00Z',
  content: null,
  parts: [],
  video_tracks: [],
  audio_tracks: [],
  text_tracks: [],
};
// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case

/** Searches as the dialog does when it opens. */
function MatchSearch() {
  useMatchSearch(UNMATCHED_FILE);
  return null;
}

// Here rather than in `packages/core`, which has no React DOM to run a hook
describe('useMatchSearch', () => {
  it("searches for the file's Content whether it's in the Library or not", () => {
    const queryClient = createQueryClient();

    renderToStaticMarkup(
      <QueryClientProvider client={queryClient}>
        <MatchSearch />
      </QueryClientProvider>,
    );

    const search = searchQuery('Example Movie', {scope: 'movies_and_tv_shows', inLibrary: false});
    const searchedKeys = queryClient
      .getQueryCache()
      .getAll()
      .map(query => query.queryKey);
    expect(searchedKeys).toEqual([search.queryKey]);
  });
});
