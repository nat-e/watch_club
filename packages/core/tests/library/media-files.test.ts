import {QueryObserver} from '@tanstack/react-query';
import {client, type MediaFile, type MediaFilePage} from '@watchclub/api';
import {afterEach, describe, expect, it, vi} from 'vitest';
import {
  changeFilters,
  clearFilters,
  DEFAULT_MEDIA_BROWSER_QUERY,
  isFiltered,
  type MediaBrowserQuery,
  mediaFileDetails,
  mediaFilesPagination,
  mediaFilesQuery,
  parseMediaBrowserQuery,
  sortBy,
  sortDirection,
} from '../../src/library/media-files';
import {createQueryClient} from '../../src/query-client';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

afterEach(() => {
  vi.unstubAllGlobals();
});

/** The Media Browser on its third page, searched, filtered and sorted from Z to A. */
const FILTERED: MediaBrowserQuery = {
  search: 'kid 1080p',
  sourceId: 'source-1',
  unmatched: true,
  sort: 'title',
  reversed: true,
  page: 3,
  selectedId: 'file-1',
};

/** Returns an Unmatched video of 2 hours at the path, without tracks. */
function mediaFile(path: string): MediaFile {
  return {
    id: 'file-1',
    // biome-ignore-start lint/style/useNamingConvention: the API uses snake_case field names
    source_id: 'source-1',
    media_type: 'movie',
    path,
    size: 4_200_000_000,
    format: 'matroska,webm',
    duration_seconds: 7200,
    bit_rate: 4_666_666,
    definition: '1080p',
    added_at: new Date().toISOString(),
    content: null,
    parts: [],
    video_tracks: [],
    audio_tracks: [],
    text_tracks: [],
    // biome-ignore-end lint/style/useNamingConvention: the API uses snake_case field names
  };
}

describe('parseMediaBrowserQuery', () => {
  it("reads a URL's text", () => {
    expect(
      parseMediaBrowserQuery({
        search: 'kid 1080p',
        sourceId: 'source-1',
        unmatched: 'true',
        sort: 'title',
        reversed: 'true',
        page: '3',
        selectedId: 'file-1',
      }),
    ).toEqual(FILTERED);
  });

  it('leaves out the values that can’t be part of a query', () => {
    expect(
      parseMediaBrowserQuery({
        search: 3,
        sourceId: '',
        unmatched: 'yes',
        sort: 'size',
        reversed: 1,
        page: '2.5',
        selectedId: '',
      }),
    ).toEqual(DEFAULT_MEDIA_BROWSER_QUERY);
  });
});

describe('sortBy', () => {
  it('sorts the newest first and from A, then the other way', () => {
    const byTitle = sortBy(DEFAULT_MEDIA_BROWSER_QUERY, 'title');
    const fromZ = sortBy(byTitle, 'title');

    expect(sortDirection(DEFAULT_MEDIA_BROWSER_QUERY)).toBe('descending');
    expect(sortDirection(byTitle)).toBe('ascending');
    expect(sortDirection(fromZ)).toBe('descending');
    expect(sortDirection(sortBy(fromZ, 'added'))).toBe('descending');
    expect(sortDirection(sortBy(DEFAULT_MEDIA_BROWSER_QUERY, 'added'))).toBe('ascending');
  });

  it('goes back to the first page', () => {
    expect(sortBy(FILTERED, 'added')).toEqual({
      ...FILTERED,
      sort: 'added',
      reversed: false,
      page: 1,
    });
  });
});

describe('the filters', () => {
  it('go back to the first page when they change', () => {
    expect(changeFilters(FILTERED, {unmatched: false})).toEqual({
      ...FILTERED,
      unmatched: false,
      page: 1,
    });
  });

  it('clear with the search, and keep the sort and selected file', () => {
    const cleared = clearFilters(FILTERED);

    expect(cleared).toEqual({
      ...DEFAULT_MEDIA_BROWSER_QUERY,
      sort: 'title',
      reversed: true,
      selectedId: 'file-1',
    });
    expect(isFiltered(FILTERED)).toBe(true);
    expect(isFiltered(cleared)).toBe(false);
  });
});

describe('mediaFilesQuery', () => {
  it('asks for the page of the search, filters and sort, without the selected file', async () => {
    // biome-ignore-start lint/style/useNamingConvention: the API uses snake_case field names
    const page: MediaFilePage = {
      media_files: [],
      page: 3,
      page_size: 20,
      total_count: 41,
      unmatched_count: 41,
    };
    // biome-ignore-end lint/style/useNamingConvention: the API uses snake_case field names
    const urls: URL[] = [];
    vi.stubGlobal('fetch', (request: Request) => {
      urls.push(new URL(request.url));
      return Promise.resolve(Response.json(page));
    });
    const observer = new QueryObserver(createQueryClient(), mediaFilesQuery(FILTERED));
    const unsubscribe = observer.subscribe(() => undefined);

    await vi.waitFor(() => {
      expect(observer.getCurrentResult().data).toEqual(page);
    });

    expect(urls.map(url => url.search)).toEqual([
      '?search=kid%201080p&source_id=source-1&unmatched=true&sort=title&direction=descending&page=3',
    ]);
    unsubscribe();
  });
});

describe('mediaFilesPagination', () => {
  /** Returns page `number` of a Media Browser of `count` files, 20 a page. */
  function page(number: number, count: number): MediaFilePage {
    const shown = Math.min(20, count - (number - 1) * 20);
    return {
      // biome-ignore-start lint/style/useNamingConvention: the API uses snake_case field names
      media_files: Array.from({length: shown}, () => mediaFile('The Kid.mkv')),
      page: number,
      page_size: 20,
      total_count: count,
      unmatched_count: 0,
      // biome-ignore-end lint/style/useNamingConvention: the API uses snake_case field names
    };
  }

  it("places the page's files among all of them", () => {
    expect(mediaFilesPagination(page(2, 45))).toMatchObject({
      firstPosition: 21,
      lastPosition: 40,
      pageCount: 3,
    });
    expect(mediaFilesPagination(page(3, 45))).toMatchObject({firstPosition: 41, lastPosition: 45});
  });

  it('offers the first and last pages and those next to this one, with gaps', () => {
    expect(mediaFilesPagination(page(1, 45)).pages).toEqual([1, 2, 3]);
    expect(mediaFilesPagination(page(5, 200)).pages).toEqual([1, null, 4, 5, 6, null, 10]);
    expect(mediaFilesPagination(page(10, 200)).pages).toEqual([1, null, 9, 10]);
    expect(mediaFilesPagination(page(3, 200)).pages).toEqual([1, 2, 3, 4, null, 10]);
  });

  it('has one page without files', () => {
    expect(mediaFilesPagination(page(1, 0))).toEqual({
      firstPosition: 0,
      lastPosition: 0,
      pageCount: 1,
      pages: [1],
    });
  });
});

describe('mediaFileDetails', () => {
  it('names an Unmatched file by its name', () => {
    const details = mediaFileDetails(mediaFile('Movies/The Kid (1921)/The Kid.mkv'), 'en-US');

    expect(details.title).toBe('The Kid.mkv');
    expect(details.fileName).toBe('The Kid.mkv');
    expect(details.date).toBeNull();
    expect(details.size).toBe('4.2 GB');
  });

  it('names a file by its Content, with its TV Show Episodes and Parts, each once', () => {
    const file: MediaFile = {
      ...mediaFile('Sherlock Jr/S01E01-E02.mkv'),
      content: {
        id: 'content-1',
        // biome-ignore-start lint/style/useNamingConvention: the API uses snake_case field names
        content_type: 'tv_show',
        external_id: '1',
        title: 'Sherlock Jr.',
        poster: null,
        release_date: '1924-04-21',
      },
      parts: [
        {media_id: 'm1', group_number: 1, number_in_group: 1, title: null, number: 1, name: null},
        {media_id: 'm1', group_number: 1, number_in_group: 1, title: null, number: 2, name: null},
        {media_id: 'm2', group_number: 1, number_in_group: 2, title: null, number: 1, name: null},
        {
          media_id: 'm3',
          group_number: null,
          number_in_group: null,
          title: null,
          number: 3,
          name: 'Main Card',
        },
        {
          media_id: 'm4',
          group_number: null,
          number_in_group: null,
          title: null,
          number: 1,
          name: null,
        },
        // biome-ignore-end lint/style/useNamingConvention: the API uses snake_case field names
      ],
    };

    const details = mediaFileDetails(file, 'en-US');

    expect(details.title).toBe('Sherlock Jr.');
    expect(details.date).toBe('1924');
    expect(details.partNames).toEqual(['S01E01', 'S01E02', 'Main Card']);
  });

  it('describes the tracks, with each language once', () => {
    const file: MediaFile = {
      ...mediaFile('Waxworks.mkv'),
      // biome-ignore-start lint/style/useNamingConvention: the API uses snake_case field names
      video_tracks: [
        {...videoTrack(1280, 720), is_default: false},
        {...videoTrack(1920, 800), codec: 'hevc', frame_rate: 23.976},
      ],
      audio_tracks: [audioTrack('fr-CA', 6), audioTrack('fr-CA', 2), audioTrack(null, null)],
      text_tracks: [
        {...textTrack('en'), is_sdh: true},
        {...textTrack('de'), subtitle_file_path: 'Waxworks.de.srt'},
      ],
      // biome-ignore-end lint/style/useNamingConvention: the API uses snake_case field names
    };

    const details = mediaFileDetails(file, 'en-US');

    expect([details.resolution, details.videoCodec, details.frameRate]).toEqual([
      '1080p',
      'hevc',
      24,
    ]);
    expect(details.audioTracks.map(track => track.channels)).toEqual(['5.1', '2.0', null]);
    expect(details.audioTracks[2]?.language).toBeNull();
    expect(details.audioLanguages.map(language => language.name)).toEqual(['French (Canada)']);
    expect(details.subtitleLanguages.map(language => language.name)).toEqual(['English', 'German']);
    expect(details.subtitleTracks[0]).toMatchObject({isSdh: true, isForced: false});
  });

  it('gives what to correct of a track: the details in use, and the detected ones', () => {
    const file: MediaFile = {
      ...mediaFile('Waxworks.mkv'),
      // biome-ignore-start lint/style/useNamingConvention: the API uses snake_case field names
      audio_tracks: [{...audioTrack('da', 6), detected: {language: 'en'}}],
      text_tracks: [
        {
          ...textTrack('da'),
          is_sdh: true,
          detected: {language: null, is_forced: true, is_sdh: false},
        },
      ],
      // biome-ignore-end lint/style/useNamingConvention: the API uses snake_case field names
    };

    const details = mediaFileDetails(file, 'en-US');

    expect(details.audioTracks[0]?.correctable).toEqual({
      id: 'audio-track-1',
      mediaFileId: 'file-1',
      kind: 'audio',
      details: {language: 'da', isForced: false, isSdh: false},
      detected: {language: 'en', isForced: false, isSdh: false},
    });
    expect(details.subtitleTracks[0]?.correctable).toEqual({
      id: 'text-track-1',
      mediaFileId: 'file-1',
      kind: 'text',
      details: {language: 'da', isForced: false, isSdh: true},
      detected: {language: null, isForced: true, isSdh: false},
    });
  });

  it('can play a matched video, but not an Unmatched one or an ebook', () => {
    const matched: MediaFile = {
      ...mediaFile('The Paper Comet.mkv'),
      content: {
        id: 'content-1',
        // biome-ignore-start lint/style/useNamingConvention: the API uses snake_case field names
        content_type: 'movie',
        external_id: '1',
        title: 'The Paper Comet',
        poster: null,
        release_date: null,
        // biome-ignore-end lint/style/useNamingConvention: the API uses snake_case field names
      },
    };
    const unmatched: MediaFile = {...matched, content: null};
    // biome-ignore lint/style/useNamingConvention: the API uses snake_case field names
    const ebook: MediaFile = {...matched, media_type: 'ebook'};

    expect(mediaFileDetails(matched, 'en-US').canPlay).toBe(true);
    expect(mediaFileDetails(unmatched, 'en-US').canPlay).toBe(false);
    expect(mediaFileDetails(ebook, 'en-US').canPlay).toBe(false);
  });
});

/** Returns the default Video Track of a video of this size, in H.264. */
function videoTrack(width: number, height: number): MediaFile['video_tracks'][number] {
  return {
    // biome-ignore-start lint/style/useNamingConvention: the API uses snake_case field names
    stream_index: 0,
    codec: 'h264',
    profile: null,
    level: null,
    width,
    height,
    frame_rate: null,
    bit_rate: null,
    bit_depth: null,
    hdr_format: null,
    is_default: true,
    // biome-ignore-end lint/style/useNamingConvention: the API uses snake_case field names
  };
}

/** Returns an E-AC-3 Audio Track in the language, with this many channels. */
function audioTrack(
  language: string | null,
  channels: number | null,
): MediaFile['audio_tracks'][number] {
  return {
    id: 'audio-track-1',
    // biome-ignore-start lint/style/useNamingConvention: the API uses snake_case field names
    stream_index: 1,
    codec: 'eac3',
    language,
    title: null,
    channels,
    is_default: false,
    is_commentary: false,
    is_audio_description: false,
    detected: {language},
    // biome-ignore-end lint/style/useNamingConvention: the API uses snake_case field names
  };
}

/** Returns an SRT Text Track of the video, in the language. */
function textTrack(language: string): MediaFile['text_tracks'][number] {
  return {
    id: 'text-track-1',
    // biome-ignore-start lint/style/useNamingConvention: the API uses snake_case field names
    stream_index: 2,
    codec: 'subrip',
    language,
    title: null,
    is_default: false,
    is_forced: false,
    is_sdh: false,
    detected: {language, is_forced: false, is_sdh: false},
    subtitle_file_path: null,
    // biome-ignore-end lint/style/useNamingConvention: the API uses snake_case field names
  };
}
