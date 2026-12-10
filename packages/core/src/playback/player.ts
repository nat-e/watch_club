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
  type PlaybackMediaFileResponse,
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
 * Returns the Media that Play opens among a Content's Media: the first one in the Library, such as
 * a TV Show's first Episode, which the API lists in watching order, its specials last.
 */
export function firstMediaToPlay(media: readonly Media[]): Media | undefined {
  return media.find(item => item.is_in_library);
}

/** The moves the Player leaves to the app, which knows its screens. */
export interface PlayerNavigation {
  /** Opens another Media in the Player, such as the next TV Show Episode */
  openMedia: (mediaId: string) => void;
  /** Leaves the Player, such as when the Media ends */
  close: () => void;
}

/** What the Player plays when it moves: another Media File of the Media, or another Media. */
export type ToPlay = {kind: 'mediaFile'; mediaFileId: string} | {kind: 'media'; mediaId: string};

/** The way the Player moves from the Media File it plays. */
export type PlayerDirection = 'next' | 'previous';

/**
 * Returns the Media File the Player plays: the one its moves picked among the Media's, else the
 * Media's first.
 */
export function mediaFilePlaying(
  playback: PlaybackResponse,
  pickedMediaFileId: string | null,
): PlaybackMediaFileResponse | undefined {
  const picked = playback.media_files.find(file => file.media_file_id === pickedMediaFileId);
  return picked ?? playback.media_files[0];
}

/**
 * Returns what the Player plays on either side of the Media File it plays: the Media File beside
 * it, else the TV Show Episode beside the Media, or nothing at the ends.
 */
export function toPlayBeside(
  playback: PlaybackResponse,
  playing: PlaybackMediaFileResponse,
  direction: PlayerDirection,
): ToPlay | undefined {
  const playingIndex = playback.media_files.findIndex(
    file => file.media_file_id === playing.media_file_id,
  );
  const beside = playback.media_files[direction === 'next' ? playingIndex + 1 : playingIndex - 1];
  if (beside !== undefined) {
    return {kind: 'mediaFile', mediaFileId: beside.media_file_id};
  }

  const episodeId = direction === 'next' ? playback.next_media_id : playback.previous_media_id;
  return episodeId === null ? undefined : {kind: 'media', mediaId: episodeId};
}

/**
 * Returns the line under the Player's title, such as "S06E15 · Part 2": the TV Show Episode's code,
 * then the Parts the Media File playing holds, unless it holds every Part of the Media. `partName`
 * names a Part in the app's language. A Movie in one file has none.
 */
export function playerSubtitle(
  playback: PlaybackResponse,
  playing: PlaybackMediaFileResponse,
  partName: (part: PlaybackPart) => string,
): string | null {
  const names: string[] = [];
  if (playback.media.number_in_group !== null) {
    names.push(episodeCode(playback.media));
  }

  // The Media's Parts, which its Media Files hold once each: a file holding them all needs no name
  const partsOfTheMedia = playback.media_files.flatMap(mediaFile => mediaFile.parts);
  if (playing.parts.length < partsOfTheMedia.length) {
    // i18next-instrument-ignore: a separator, the same in every language
    names.push(playing.parts.map(part => partName(part)).join(', '));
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
      /** The Media File playing, which each app keys its player on */
      mediaFileId: string;
      /** Its master playlist, with the stream token */
      url: string;
    };

/** The Player's stream, titles and moves, from `usePlayerPlayback`. */
export interface PlayerPlayback {
  /** The stream to play, while it loads, once it's ready, and when it can't be played */
  stream: PlayerStream;
  /** Such as "Friends" */
  title: string;
  /** Such as "S06E15 · Part 2", or none for a Movie in one Media File */
  subtitle: string | null;
  /** Plays the next Media File, else the next TV Show Episode, or none after the last of both */
  playNext?: () => void;
  /** Plays the previous Media File, else the previous TV Show Episode, or none before the first */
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

  // The Media File the Player's moves picked, forgotten when the app opens another Media: that
  // Media starts on its first file, even one the Player played before
  const [picked, setPicked] = useState<{mediaId: string; mediaFileId: string | null}>({
    mediaId,
    mediaFileId: null,
  });
  if (picked.mediaId !== mediaId) {
    setPicked({mediaId, mediaFileId: null});
  }
  const pickedMediaFileId = picked.mediaId === mediaId ? picked.mediaFileId : null;

  const playing =
    playback.data === undefined ? undefined : mediaFilePlaying(playback.data, pickedMediaFileId);

  /** Returns what the Player does to move that way, or nothing when it has nowhere to go. */
  const moveHandler = (direction: PlayerDirection): (() => void) | undefined => {
    if (playback.data === undefined || playing === undefined) {
      return undefined;
    }
    const toPlay = toPlayBeside(playback.data, playing, direction);
    if (toPlay === undefined) {
      return undefined;
    }
    if (toPlay.kind === 'mediaFile') {
      return () => {
        setPicked({mediaId, mediaFileId: toPlay.mediaFileId});
      };
    }
    return () => {
      navigation.openMedia(toPlay.mediaId);
    };
  };

  /** Plays the next Media File, else the next TV Show Episode */
  const playNext = moveHandler('next');
  /** Plays the previous Media File, else the previous TV Show Episode */
  const playPrevious = moveHandler('previous');

  let stream: PlayerStream;
  if (playback.isPending) {
    stream = {status: 'loading'};
  } else if (playing === undefined) {
    // A Playback that names no Media File, like a Media that left the Library, is a video we
    // don't have. Anything else that stopped the request is worth trying again
    const isMissing = playback.isSuccess || hasCode(playback.error, 'not_in_library');
    stream = {
      status: 'failed',
      message: isMissing ? t($ => $.core.player.notFound) : t($ => $.core.player.playFailed),
    };
  } else {
    stream = {
      status: 'ready',
      mediaFileId: playing.media_file_id,
      url: absoluteStreamUrl(playing.stream_url),
    };
  }

  const namePart = (part: PlaybackPart) =>
    part.name ?? t($ => $.core.player.part, {number: part.number});

  return {
    stream,
    title: playback.data?.content.title ?? '',
    subtitle:
      playback.data === undefined || playing === undefined
        ? null
        : playerSubtitle(playback.data, playing, namePart),
    playNext,
    playPrevious,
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
