/**
 * The Player: what each app shows while a User watches a Media, and what its controls do. Both apps
 * draw it and leave the rules here.
 */
import {queryOptions, useQuery} from '@tanstack/react-query';
import {
  type Content,
  type ContentType,
  client,
  getPlaybackOptions,
  hasCode,
  type Media,
  type PlaybackPart,
  type PlaybackResponse,
  type RecommendedContent,
} from '@watchclub/api';
import {useCallback, useRef, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {episodeCode, mediaQuery} from '../contents/media';
import {availabilityQuery} from '../requests/requests';

/** The Content Types the Player plays: every one but a Book, which Users read instead */
const PLAYABLE_CONTENT_TYPES: readonly ContentType[] = ['movie', 'tv_show', 'sports_event'];

/** The season a TV Show's specials are in, which play after its other seasons */
const SPECIALS_SEASON = 0;

/**
 * Returns the URL a player streams the Media File from: the API's, as the mobile app's player
 * only takes whole URLs, where the web app's reads the server's own path.
 */
function absoluteStreamUrl(path: string): string {
  const instanceUrl = client.getConfig().baseUrl;
  return instanceUrl === undefined ? path : new URL(path, instanceUrl).toString();
}

/** Returns the query of what the Player plays for a Media: its Media Files, with their stream URLs. */
export function playbackQuery(mediaId: string) {
  return queryOptions({
    // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
    ...getPlaybackOptions({path: {media_id: mediaId}}),
    // Read when the Player opens the Media, and kept while it plays it: each answer carries its own
    // stream tokens, and reading it again would start the Media File over
    staleTime: Number.POSITIVE_INFINITY,
  });
}

/**
 * Returns the Media that Play opens for the Content, or undefined while it loads, for a Book,
 * which Users read instead, and for a Content no Media File holds a Part of.
 */
export function useMediaToPlay(content: Content | RecommendedContent): Media | undefined {
  const {data: availability} = useQuery(availabilityQuery(content.id));
  const isPlayable =
    PLAYABLE_CONTENT_TYPES.includes(content.content_type) && availability?.kind === 'in_library';
  const {data: media} = useQuery({...mediaQuery(content.id), enabled: isPlayable});

  // A Content the Player doesn't play has nothing to play, even once its Media are in the cache
  if (!isPlayable || media === undefined) {
    return undefined;
  }
  return firstMediaToPlay(media);
}

/**
 * Returns the Media that Play opens among a Content's Media, which the API lists in watching
 * order: the first one in the Library, such as a TV Show's first Episode, and a special only when
 * no season has one.
 */
export function firstMediaToPlay(media: readonly Media[]): Media | undefined {
  const inLibrary = media.filter(item => item.is_in_library);
  // Specials are season 0, which the API lists before the seasons
  return inLibrary.find(item => item.group_number !== SPECIALS_SEASON) ?? inLibrary[0];
}

/** The moves the Player leaves to the app, which knows its screens. */
export interface PlayerNavigation {
  /** Opens another Media in the Player, such as the next TV Show Episode */
  openMedia: (mediaId: string) => void;
  /** Leaves the Player, such as when the Media ends */
  close: () => void;
}

/** What the Player plays when it moves: another Media File of the Media, or another Media. */
export type ToPlay =
  | {
      kind: 'mediaFile';
      /** Its place among the Playback's Media Files */
      index: number;
    }
  | {kind: 'media'; mediaId: string};

/** The way the Player moves from the Media File it plays. */
export type PlayerDirection = 'next' | 'previous';

/**
 * Returns what the Player plays on either side of the Media File at `playingIndex`: the Media File
 * beside it, else the TV Show Episode beside the Media, or nothing at the ends.
 */
export function toPlay(
  playback: PlaybackResponse,
  playingIndex: number,
  direction: PlayerDirection,
): ToPlay | undefined {
  const besideIndex = direction === 'next' ? playingIndex + 1 : playingIndex - 1;
  if (besideIndex >= 0 && besideIndex < playback.media_files.length) {
    return {kind: 'mediaFile', index: besideIndex};
  }

  const episodeId = direction === 'next' ? playback.next_media_id : playback.previous_media_id;
  return episodeId === null ? undefined : {kind: 'media', mediaId: episodeId};
}

/**
 * Returns the line under the Player's title, such as "S06E15 · Part 2": the TV Show Episode's code,
 * then the Parts the Media File playing holds, which a Media of one Part leaves out. `partName`
 * names a Part in the app's language. A Movie has none.
 */
export function playerSubtitle(
  playback: PlaybackResponse,
  playingIndex: number,
  partName: (part: PlaybackPart) => string,
): string | null {
  const names: string[] = [];
  if (playback.media.number_in_group !== null) {
    names.push(episodeCode(playback.media));
  }

  const parts = playback.media_files.flatMap(mediaFile => mediaFile.parts);
  if (parts.length > 1) {
    const partsPlaying = playback.media_files[playingIndex]?.parts ?? [];
    names.push(...partsPlaying.map(part => partName(part)));
  }

  // i18next-instrument-ignore: a separator, the same in every language
  return names.length === 0 ? null : names.join(' · ');
}

/** The stream of the Media File playing: how far it got, and what the Player draws of it. */
export type PlayerStream =
  | {status: 'loading'}
  | {
      status: 'failed';
      /** The message the Player shows when it can't play the Media */
      message: string;
    }
  | {
      status: 'ready';
      /** The master playlist of the Media File playing, with its token */
      url: string;
    };

/** The Player's stream, titles and moves, from `usePlayerPlayback`. */
export interface PlayerPlayback {
  /** The stream to play, while it loads, once it's ready, and when it can't be played */
  stream: PlayerStream;
  /** Such as "Friends" */
  title: string;
  /** Such as "S06E15 · Part 2", or none for a Movie */
  subtitle: string | null;
  /** Plays the next or previous Media File, else TV Show Episode, or none when there's neither */
  playNext?: () => void;
  playPrevious?: () => void;
  /** Plays what comes after the Media File that ended, or closes the Player */
  handleMediaFileEnded: () => void;
}

/**
 * Returns what the Player shows and does while it plays the Media: the Media File playing, its
 * stream URL and titles, and the moves to the Media Files and TV Show Episodes around it. The app
 * passes how it opens another Media and closes the Player, and only draws the rest.
 */
export function usePlayerPlayback(mediaId: string, navigation: PlayerNavigation): PlayerPlayback {
  const {t} = useTranslation('core');
  const playback = useQuery(playbackQuery(mediaId));

  // The Media File playing, which the Player's moves change. Another Media starts over at its first
  const [playing, setPlaying] = useState({mediaId, index: 0});
  const playingIndex = playing.mediaId === mediaId ? playing.index : 0;
  const streamUrl = playback.data?.media_files[playingIndex]?.stream_url;

  /** Returns what the Player does to move that way, or nothing when it has nowhere to go. */
  const move = (direction: PlayerDirection): (() => void) | undefined => {
    const toPlayNow =
      playback.data === undefined ? undefined : toPlay(playback.data, playingIndex, direction);
    if (toPlayNow === undefined) {
      return undefined;
    }
    if (toPlayNow.kind === 'mediaFile') {
      return () => {
        setPlaying({mediaId, index: toPlayNow.index});
      };
    }
    return () => {
      navigation.openMedia(toPlayNow.mediaId);
    };
  };
  const playNext = move('next');

  let stream: PlayerStream;
  if (playback.isPending) {
    stream = {status: 'loading'};
  } else if (streamUrl === undefined) {
    // A Playback that names no Media File, like a Media that left the Library, is a video we
    // don't have. Anything else that stopped the request is worth trying again
    const isMissing = playback.isSuccess || hasCode(playback.error, 'not_in_library');
    stream = {
      status: 'failed',
      message: isMissing ? t($ => $.core.player.notFound) : t($ => $.core.player.playFailed),
    };
  } else {
    stream = {status: 'ready', url: absoluteStreamUrl(streamUrl)};
  }

  const namePart = (part: PlaybackPart) =>
    part.name ?? t($ => $.core.player.part, {number: part.number});

  return {
    stream,
    title: playback.data?.content.title ?? '',
    subtitle:
      playback.data === undefined ? null : playerSubtitle(playback.data, playingIndex, namePart),
    playNext,
    playPrevious: move('previous'),
    // After the last Media File and TV Show Episode, the Player closes
    handleMediaFileEnded: playNext ?? navigation.close,
  };
}

/** The Player's one reload after an error stops the video, from `useStreamRetry`. */
export interface StreamRetry {
  /** The number of times an error made the Player reload the stream: 0, then 1 */
  count: number;
  /** The second the video stopped at, which a reloaded stream plays from */
  resumeAt: number;
  /** Whether the Player shows the error, which a reload didn't get past */
  hasFailed: boolean;
  /** The message the Player shows once it has failed */
  message: string;
  /** Remembers where the video is, so that a reload picks it up there */
  handleProgress: (position: number) => void;
  /** Reloads the stream once from where it stopped, then shows the error */
  handleError: () => void;
}

/**
 * Returns what the Player does when an error stops the video: it reloads the stream once from
 * where it stopped, then shows the error. The app only reloads its own player, when `count` goes
 * up.
 */
export function useStreamRetry(): StreamRetry {
  const {t} = useTranslation('core');
  const [reload, setReload] = useState({count: 0, resumeAt: 0});
  const [hasFailed, setHasFailed] = useState(false);
  // The video's position, which changes too often to draw
  const position = useRef(0);
  // The reloads, which `handleError` reads: a player that fails twice in a row calls it again
  // before React draws the first reload, and the state would still say none happened
  const reloads = useRef(0);

  const handleProgress = useCallback((seconds: number) => {
    position.current = seconds;
  }, []);

  const handleError = useCallback(() => {
    if (reloads.current > 0) {
      setHasFailed(true);
      return;
    }
    reloads.current += 1;
    setReload({count: reloads.current, resumeAt: position.current});
  }, []);

  return {
    ...reload,
    hasFailed,
    message: t($ => $.core.player.playFailed),
    handleProgress,
    handleError,
  };
}
