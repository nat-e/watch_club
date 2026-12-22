/**
 * Media: what Users play inside a Content, such as each of a TV Show's Episodes, as both apps show
 * them.
 */
import {queryOptions, useQuery} from '@tanstack/react-query';
import {listMediaOfContentOptions, type Media} from '@watchclub/api';
import {useState} from 'react';
import {useTranslation} from 'react-i18next';
import {longDate, useFormatRuntime} from './content';

/**
 * Returns the query of a Content's Media in watching order, such as a TV Show's Episodes by season
 * and number, its specials last, with their texts in the User's Locale: the list the Episode rows
 * show, in the order the server also picks what the User watches next in.
 */
export function mediaQuery(contentId: string) {
  // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
  return queryOptions(listMediaOfContentOptions({path: {content_id: contentId}}));
}

/** The Media of one group, such as a TV Show's season. */
export interface MediaGroup {
  /** Its number, such as a season's */
  number: number;
  media: Media[];
}

/**
 * Returns the Media by group, in the order the API lists them, such as a TV Show's Episodes by
 * season. Media without a group, such as a Movie's, are left out.
 */
export function groupMedia(media: readonly Media[]): MediaGroup[] {
  const groups: MediaGroup[] = [];
  for (const item of media) {
    if (item.group_number === null) {
      continue;
    }
    const lastGroup = groups.at(-1);
    if (lastGroup?.number === item.group_number) {
      lastGroup.media.push(item);
    } else {
      groups.push({number: item.group_number, media: [item]});
    }
  }
  return groups;
}

/** A TV Show's Episodes, as a screen shows them: by season, one season at a time. */
export interface Episodes {
  /** The progress of loading them: they load when the screen opens */
  status: 'loading' | 'failed' | 'done';
  /** The seasons and their Episodes, in order */
  seasons: MediaGroup[];
  /** The season shown: the one the User picked, else the first. None until they load */
  season?: MediaGroup;
  /** Shows the season with this number */
  pickSeason: (number: number) => void;
  /** Loads them again, after they failed */
  retry: () => void;
}

/** Returns the Episodes of the TV Show with this ID, by season. */
export function useEpisodes(contentId: string): Episodes {
  const media = useQuery(mediaQuery(contentId));
  const [pickedSeason, setPickedSeason] = useState<number | null>(null);
  const seasons = media.data ? groupMedia(media.data) : [];
  return {
    status: media.data ? 'done' : media.isError ? 'failed' : 'loading',
    seasons,
    season: seasons.find(season => season.number === pickedSeason) ?? seasons[0],
    pickSeason: setPickedSeason,
    retry: () => {
      void media.refetch();
    },
  };
}

/** The details a TV Show Episode's row shows, as the app's language writes them. */
export interface EpisodeDetails {
  /** Its season and number, such as "S01E02" */
  code: string;
  /** Its number in its season, which its labels name, such as 2 */
  number: number;
  runtime: string | null;
  /** When it comes out, while it isn't out yet, such as "Out on June 3, 2026" */
  releaseNote: string | null;
  /** Whether it's out: it has a release date, today or before */
  isOut: boolean;
  /** Whether Play opens it: a Media File holds it */
  canPlay: boolean;
}

/** Returns the details of a TV Show Episode's row. */
export function useEpisodeDetails(episode: Media): EpisodeDetails {
  const {t, i18n} = useTranslation('core');
  const formatRuntime = useFormatRuntime();
  const isOut = isReleased(episode);
  let releaseNote: string | null = null;
  if (episode.release_date === null) {
    releaseNote = t($ => $.core.episodes.notOutYet);
  } else if (!isOut) {
    releaseNote = t($ => $.core.episodes.outOn, {
      date: longDate(episode.release_date, i18n.language),
    });
  }
  return {
    code: episodeCode(episode),
    number: episode.number_in_group ?? 0,
    runtime: episode.runtime_seconds === null ? null : formatRuntime(episode.runtime_seconds),
    releaseNote,
    isOut,
    canPlay: episode.is_in_library,
  };
}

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

/**
 * Returns whether the Media is released: it has a release date, today or before. The day is in UTC
 * as on the server, which only marks released Episodes as watched.
 */
export function isReleased(media: Media): boolean {
  const today = new Date().toISOString().slice(0, 'YYYY-MM-DD'.length);
  return media.release_date !== null && media.release_date <= today;
}
