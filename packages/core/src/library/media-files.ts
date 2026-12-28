/**
 * The Media Browser: the Instance Administrator looks through every Media File, Unmatched ones
 * included, a page at a time, and plays one, matches it by hand, corrects its tracks or removes it.
 * Only the web app shows it.
 */
import {
  keepPreviousData,
  mutationOptions,
  type QueryClient,
  queryOptions,
  useMutation,
  useQuery,
} from '@tanstack/react-query';
import * as api from '@watchclub/api';
import {useState} from 'react';
import {contentQuery, releaseText} from '../contents/content';
import {episodeCode} from '../contents/episode-code';
import {groupMedia, type MediaGroup, mediaQuery} from '../contents/media';
import {type Search, useSearch, useTypedQuery} from '../contents/search';
import {formatTimeAgo, type LanguageLabel, languageLabel} from '../l10n';
import {sourcesQuery} from '../sources/sources';
import {reloadLibrary} from './browse';
import {definitionName, eachLanguageOnce, formatSize} from './file-details';
import type {CorrectableTrack} from './track-corrections';

/** The Media Browser's search and filters. An empty one keeps every file. */
export interface MediaFileFilters {
  /**
   * The words that the kept files all have in their path or their Content's title, in any order,
   * whatever the case and accents
   */
  search: string;
  /** The ID of the Source whose files it keeps */
  sourceId: string | null;
  /** Whether it keeps only the Unmatched files */
  unmatched: boolean;
}

/** The Media Browser's search, filters, sort, page and selected file, as its URL holds them. */
export interface MediaBrowserQuery extends MediaFileFilters {
  sort: api.MediaFileSort;
  /** Whether the sort goes the other way than it starts: the oldest first for Added, Z to A for Title */
  reversed: boolean;
  /** From 1 */
  page: number;
  /** The Media File whose details show beside the list, when it's on the page */
  selectedId: string | null;
}

/** The filters that are off */
const NO_FILTERS: MediaFileFilters = {search: '', sourceId: null, unmatched: false};

/** The Media Browser as it first opens: every file, the latest added first */
export const DEFAULT_MEDIA_BROWSER_QUERY: MediaBrowserQuery = {
  ...NO_FILTERS,
  sort: 'added',
  reversed: false,
  page: 1,
  selectedId: null,
};

/** The orders the Media Browser's columns sort it in */
const MEDIA_FILE_SORTS: readonly api.MediaFileSort[] = ['added', 'title'];

/**
 * Returns the query that loosely typed values describe, such as a URL's text, without the values
 * that can't be part of one. What they leave out is as in `DEFAULT_MEDIA_BROWSER_QUERY`.
 */
export function parseMediaBrowserQuery(values: Record<string, unknown>): MediaBrowserQuery {
  const text = (value: unknown) => (typeof value === 'string' && value !== '' ? value : null);
  const isOn = (value: unknown) => value === true || value === 'true';
  const page = Number(values.page);
  return {
    search: text(values.search) ?? '',
    sourceId: text(values.sourceId),
    unmatched: isOn(values.unmatched),
    sort: MEDIA_FILE_SORTS.find(sort => sort === values.sort) ?? DEFAULT_MEDIA_BROWSER_QUERY.sort,
    reversed: isOn(values.reversed),
    page: Number.isInteger(page) && page > 1 ? page : 1,
    selectedId: text(values.selectedId),
  };
}

/** Returns the direction the query sorts in. */
export function sortDirection({sort, reversed}: MediaBrowserQuery): api.SortDirection {
  // Added starts with the newest, and Title from A
  const isAscending = (sort === 'title') !== reversed;
  return isAscending ? 'ascending' : 'descending';
}

/**
 * Returns the query sorted by a column, from the first page: the other way when it's already the
 * sort, else the newest first for Added and A to Z for Title.
 */
export function sortBy(query: MediaBrowserQuery, sort: api.MediaFileSort): MediaBrowserQuery {
  return {...query, sort, reversed: sort === query.sort && !query.reversed, page: 1};
}

/** Returns the query with these filters changed, from the first page. */
export function changeFilters(
  query: MediaBrowserQuery,
  filters: Partial<MediaFileFilters>,
): MediaBrowserQuery {
  return {...query, ...filters, page: 1};
}

/** Returns whether the search or a filter is on. */
export function isFiltered(query: MediaBrowserQuery): boolean {
  return query.search.trim() !== '' || query.sourceId !== null || query.unmatched;
}

/** Returns the query without its search and filters, from the first page. */
export function clearFilters(query: MediaBrowserQuery): MediaBrowserQuery {
  return changeFilters(query, NO_FILTERS);
}

/** Returns the query of the page of Media Files, which keeps the last page while the next loads. */
export function mediaFilesQuery(query: MediaBrowserQuery) {
  const options = api.listMediaFilesOptions({
    query: {
      search: query.search,
      // biome-ignore lint/style/useNamingConvention: the API's parameters are snake_case
      source_id: query.sourceId ?? undefined,
      unmatched: query.unmatched,
      sort: query.sort,
      direction: sortDirection(query),
      page: query.page,
    },
  });
  return queryOptions({...options, placeholderData: keepPreviousData});
}

/** A page's place among the Media Browser's others, as its footer shows it. */
interface MediaFilesPagination {
  /** The positions of the page's first and last files among all of them, from 1, such as 21 and 40 */
  firstPosition: number;
  lastPosition: number;
  /** The number of pages, 1 at least */
  pageCount: number;
  /**
   * The pages to offer: the first, the last, and those next to this one, in order, with null for
   * each gap between them
   */
  pages: Array<number | null>;
}

/** Returns the page's place among the others. */
export function mediaFilesPagination(page: api.MediaFilePage): MediaFilesPagination {
  const pageCount = Math.max(1, Math.ceil(page.total_count / page.page_size));
  const firstPosition = (page.page - 1) * page.page_size + 1;
  const offered = [1, page.page - 1, page.page, page.page + 1, pageCount].filter(
    (number, index, numbers) =>
      number >= 1 && number <= pageCount && numbers.indexOf(number) === index,
  );
  offered.sort((one, other) => one - other);

  const pages: Array<number | null> = [];
  let previous = 0;
  for (const number of offered) {
    if (number > previous + 1) {
      pages.push(null);
    }
    pages.push(number);
    previous = number;
  }
  return {
    firstPosition: Math.min(firstPosition, page.total_count),
    lastPosition: firstPosition + page.media_files.length - 1,
    pageCount,
    pages,
  };
}

/** The details the Media Browser shows of a Media File, as the app's language writes them. */
export interface MediaFileDetails {
  /** Its Content's title, or its file's name when it's Unmatched */
  title: string;
  /** Its file's name, without its folders */
  fileName: string;
  /**
   * The TV Show Episodes it holds, such as "S01E02", or the names of its Parts, such as "Main Card",
   * each once
   */
  partNames: string[];
  /** The year its Content came out, or the day a Sports Event takes place */
  date: string | null;
  /** Its Definition: "4K", "1080p", "720p" or "SD", or null for an ebook */
  resolution: string | null;
  /** Its main Video Track's codec, such as `hevc` */
  videoCodec: string | null;
  /** Its main Video Track's frames per second, rounded */
  frameRate: number | null;
  audioTracks: AudioTrackDetails[];
  subtitleTracks: SubtitleTrackDetails[];
  /** The languages of its Audio Tracks, each once */
  audioLanguages: LanguageLabel[];
  /** The languages of its Text Tracks, each once */
  subtitleLanguages: LanguageLabel[];
  /** Such as "4.2 GB" */
  size: string;
  /** When an import first brought it in, such as "3 days ago" */
  added: string;
  /** Whether the Player can play it: a video that isn't Unmatched */
  canPlay: boolean;
}

/** The details the Media Browser shows of an Audio Track. */
interface AudioTrackDetails {
  /** Null when the file doesn't say, or for a tag without a name, such as `kr` */
  language: LanguageLabel | null;
  /** Such as `eac3` */
  codec: string;
  /** Such as "5.1" */
  channels: string | null;
  correctable: CorrectableTrack;
}

/** The details the Media Browser shows of a Text Track. */
interface SubtitleTrackDetails {
  /** Null when the file doesn't say, or for a tag without a name, such as `kr` */
  language: LanguageLabel | null;
  isDefault: boolean;
  /** Whether it only translates what the audio's language doesn't cover */
  isForced: boolean;
  /** Whether it also describes sounds, for deaf and hard of hearing viewers */
  isSdh: boolean;
  correctable: CorrectableTrack;
}

/** Returns the details the Media Browser shows of a Media File, in `language`, such as `fr-FR`. */
export function mediaFileDetails(mediaFile: api.MediaFile, language: string): MediaFileDetails {
  const fileName = mediaFile.path.split('/').at(-1) ?? mediaFile.path;
  const mainVideoTrack =
    mediaFile.video_tracks.find(track => track.is_default) ?? mediaFile.video_tracks[0];
  const trackLanguage = (code: string | null) =>
    code === null ? null : languageLabel(code, language);
  const audioTracks = mediaFile.audio_tracks.map<AudioTrackDetails>(track => ({
    language: trackLanguage(track.language),
    codec: track.codec,
    channels: track.channels === null ? null : channelsName(track.channels),
    correctable: {
      id: track.id,
      mediaFileId: mediaFile.id,
      kind: 'audio',
      details: {language: track.language, isForced: false, isSdh: false},
      detected: {language: track.detected.language, isForced: false, isSdh: false},
    },
  }));
  const subtitleTracks = mediaFile.text_tracks.map<SubtitleTrackDetails>(track => ({
    language: trackLanguage(track.language),
    isDefault: track.is_default,
    isForced: track.is_forced,
    isSdh: track.is_sdh,
    correctable: {
      id: track.id,
      mediaFileId: mediaFile.id,
      kind: 'text',
      details: {language: track.language, isForced: track.is_forced, isSdh: track.is_sdh},
      detected: {
        language: track.detected.language,
        isForced: track.detected.is_forced,
        isSdh: track.detected.is_sdh,
      },
    },
  }));
  const content = mediaFile.content;

  return {
    title: content?.title ?? fileName,
    fileName,
    // Each once, as a file can hold several Parts of one TV Show Episode, such as a video of both
    // halves of an episode that TVDB splits in two and TMDB keeps whole
    partNames: [...new Set(mediaFile.parts.flatMap(part => partName(part) ?? []))],
    date:
      content?.release_date == null
        ? null
        : releaseText(content.content_type, content.release_date, language),
    resolution: mediaFile.definition === null ? null : definitionName(mediaFile.definition),
    videoCodec: mainVideoTrack?.codec ?? null,
    frameRate: mainVideoTrack?.frame_rate == null ? null : Math.round(mainVideoTrack.frame_rate),
    audioTracks,
    subtitleTracks,
    audioLanguages: eachLanguageOnce(audioTracks.map(track => track.language)),
    subtitleLanguages: eachLanguageOnce(subtitleTracks.map(track => track.language)),
    size: formatSize(mediaFile.size, language),
    added: formatTimeAgo(mediaFile.added_at, language),
    canPlay: content !== null && mediaFile.media_type !== 'ebook',
  };
}

/**
 * Returns how a Part shows: a TV Show Episode's code, such as "S01E02", a Part's name, such as
 * "Main Card", or null for the whole of a Movie, a Sports Event or a Book.
 */
function partName(part: api.HeldPart): string | null {
  if (part.group_number !== null) {
    return episodeCode(part);
  }
  return part.name;
}

/** Returns an Audio Track's channels as home cinemas name them, such as "5.1" for 6. */
function channelsName(channels: number): string {
  switch (channels) {
    case 6:
      return '5.1';
    case 8:
      return '7.1';
    default:
      return `${channels}.0`;
  }
}

/** The search scope that finds the Content of each Media Type, and that Content's type */
const MATCH_SEARCHES: Record<
  api.MediaType,
  {scope: api.SearchScope; contentType: api.ContentType}
> = {
  movie: {scope: 'movies_and_tv_shows', contentType: 'movie'},
  // biome-ignore-start lint/style/useNamingConvention: the API's Media Types are snake_case
  tv_show_episode: {scope: 'movies_and_tv_shows', contentType: 'tv_show'},
  sports_event: {scope: 'sports_events', contentType: 'sports_event'},
  // biome-ignore-end lint/style/useNamingConvention: the API's Media Types are snake_case
  ebook: {scope: 'books', contentType: 'book'},
};

/** The search of a match by hand, for the Content of a Media File's Media Type. */
export interface MatchSearch {
  /** What the User types, which starts with the file's Content's title, or its file's name */
  text: string;
  setText: (text: string) => void;
  /** The text searched for, once the User paused typing */
  query: string;
  /** The Content of the file's Media Type that matches the query */
  search: Search;
}

/** Returns the search of a match by hand of the Media File. */
export function useMatchSearch(mediaFile: api.MediaFile): MatchSearch {
  const [text, setText] = useState(() => mediaFile.content?.title ?? fileTitle(mediaFile.path));
  const query = useTypedQuery(text);
  const {scope, contentType} = MATCH_SEARCHES[mediaFile.media_type];
  // Not only in the Library, which the file's Content may not be in yet
  const search = useSearch(query, {scope, inLibrary: false});
  return {
    text,
    setText,
    query,
    // A search for Movies also finds TV Shows
    search: {
      ...search,
      results: search.results.filter(result => result.content_type === contentType),
    },
  };
}

/**
 * Returns the words of a file's name, without its extension and what's in brackets, such as "The
 * Kid" for `The.Kid.(1921).[1080p].mkv`.
 */
function fileTitle(path: string): string {
  const fileName = path.split('/').at(-1) ?? path;
  return fileName
    .replace(/\.[^.]+$/, '')
    .replaceAll(/\([^)]*\)|\[[^\]]*\]|\{[^}]*\}/g, ' ')
    .replaceAll(/[\s._]+/g, ' ')
    .trim();
}

/** A match by hand of a Media File to the Media of the Content the Instance Administrator picked. */
export interface MatchToContent {
  /** The picked Content's type */
  contentType: api.ContentType;
  /** The progress of loading the Content and its Media, which the first time saves them */
  status: 'loading' | 'failed' | 'done';
  /** The Content, once it loads */
  content?: api.Content;
  /** A TV Show's seasons and their Episodes; none for other Content, which has one Media */
  seasons: MediaGroup[];
  /** The season shown: the one the User picked, else the one of the Media selected at first, else the first */
  season?: MediaGroup;
  /** Shows the season with this number */
  pickSeason: (number: number) => void;
  /**
   * The Media the file will hold: those the User ticked, else the file's own of this Content, else
   * the Content's only one
   */
  selectedMediaIds: ReadonlySet<string>;
  /** Ticks the Media, or unticks it */
  toggleMedia: (mediaId: string) => void;
  /** Whether the file can be matched: the Media loaded, and some are selected */
  canMatch: boolean;
  /**
   * Matches the file to the selected Media, then reloads the Media Browser, the Sources and Browse.
   * Throws the API's error when it fails
   */
  match: () => Promise<void>;
  isMatching: boolean;
  /** Loads the Content and its Media again, after they failed */
  retry: () => void;
}

/**
 * Returns a match by hand of the Media File to the Media of the Content. What the User ticks lasts
 * as long as the component that calls it: key that component by the picked Content.
 */
export function useMatchToContent(
  mediaFile: api.MediaFile,
  picked: api.ExternalContentId,
): MatchToContent {
  const content = useQuery(contentQuery(picked));
  // Waits for the Content, whose ID lists its Media: the empty ID is never asked for
  const media = useQuery({
    ...mediaQuery(content.data?.id ?? ''),
    enabled: content.data !== undefined,
  });
  const matchMutation = useMutation(mediaFileMatchMutation);
  const [ticked, setTicked] = useState<ReadonlySet<string> | null>(null);
  const [pickedSeason, setPickedSeason] = useState<number | null>(null);

  const allMedia = media.data ?? [];
  const holdsPickedContent =
    mediaFile.content?.content_type === picked.content_type &&
    mediaFile.content.external_id === picked.external_id;
  let defaultMediaIds: ReadonlySet<string> = new Set();
  if (holdsPickedContent) {
    defaultMediaIds = new Set(mediaFile.parts.map(part => part.media_id));
  } else if (allMedia.length === 1 && allMedia[0]) {
    defaultMediaIds = new Set([allMedia[0].id]);
  }
  const selectedMediaIds = ticked ?? defaultMediaIds;
  const seasons = groupMedia(allMedia);
  const defaultSeason = seasons.find(season =>
    season.media.some(each => defaultMediaIds.has(each.id)),
  );

  let status: MatchToContent['status'] = 'loading';
  if (content.isError || media.isError) {
    status = 'failed';
  } else if (media.data) {
    status = 'done';
  }

  return {
    contentType: picked.content_type,
    status,
    content: content.data,
    seasons,
    season: seasons.find(season => season.number === pickedSeason) ?? defaultSeason ?? seasons[0],
    pickSeason: setPickedSeason,
    selectedMediaIds,
    toggleMedia: mediaId => {
      const toggled = new Set(selectedMediaIds);
      if (!toggled.delete(mediaId)) {
        toggled.add(mediaId);
      }
      setTicked(toggled);
    },
    canMatch: status === 'done' && selectedMediaIds.size > 0,
    match: () => matchMutation.mutateAsync({id: mediaFile.id, mediaIds: [...selectedMediaIds]}),
    isMatching: matchMutation.isPending,
    retry: () => {
      void (content.isError ? content.refetch() : media.refetch());
    },
  };
}

/** A match by hand to send: the Media File, and the Media it holds the first Part of. */
interface MediaFileMatch {
  id: api.MediaFileId;
  mediaIds: api.MediaId[];
}

/**
 * The mutation that matches a Media File by hand, then reloads the Media Browser, the Sources and
 * Browse.
 */
const mediaFileMatchMutation = mutationOptions({
  mutationFn: async ({id, mediaIds}: MediaFileMatch, {client: queryClient}) => {
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    await api.matchMediaFile({path: {id}, body: {media_ids: mediaIds}, throwOnError: true});
    await reloadMediaFiles(queryClient);
  },
});

/**
 * The mutation that removes a Media File, whose file stays on disk, then reloads the Media
 * Browser, the Sources and Browse. Named apart from the API client's `removeMediaFileMutation`,
 * which doesn't reload them.
 */
export const mediaFileRemovalMutation = mutationOptions({
  mutationFn: async (id: api.MediaFileId, {client: queryClient}) => {
    await api.removeMediaFile({path: {id}, throwOnError: true});
    await reloadMediaFiles(queryClient);
  },
});

/** Reloads what shows a Media File: the Media Browser, the Sources' counts, and Browse. */
async function reloadMediaFiles(queryClient: QueryClient): Promise<void> {
  await Promise.all([
    reloadMediaBrowser(queryClient),
    queryClient.invalidateQueries({queryKey: sourcesQuery.queryKey}),
    reloadLibrary(queryClient),
  ]);
}

/** Reloads the Media Browser's list, whose Media Files hold their tracks. */
export async function reloadMediaBrowser(queryClient: QueryClient): Promise<void> {
  await queryClient.invalidateQueries({queryKey: api.listMediaFilesQueryKey()});
}
