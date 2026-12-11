/**
 * The Player: what each app shows while a User watches a Media, and what its controls do. Both apps
 * draw it and leave the rules here.
 */
import {queryOptions, useQuery} from '@tanstack/react-query';
import {
  type Availability,
  type ContentType,
  client,
  getPlaybackOptions,
  hasCode,
  type Playback,
  type PlaybackMediaFile,
  type PlaybackPart,
} from '@watchclub/api';
import {useCallback, useRef, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {episodeCode} from '../contents/media';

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
 * Returns the Media that Play opens for a Content in the Library, which the API names: a Movie's
 * or a Sports Event's Media, or a TV Show's first Episode in the Library. Null for a Book, which
 * Users read instead.
 */
export function mediaToPlay(availability: Availability, contentType: ContentType): string | null {
  if (availability.kind !== 'in_library' || !PLAYABLE_CONTENT_TYPES.includes(contentType)) {
    return null;
  }
  return availability.media_id;
}

/** The moves the Player leaves to the app, which knows its screens. */
export interface PlayerNavigation {
  /** Opens another Media in the Player, such as the next TV Show Episode */
  openMedia: (mediaId: string) => void;
  /** Leaves the Player, such as when the Media ends */
  close: () => void;
}

/** A destination the Player moves to: another Media File of the Media, or another Media. */
export type PlaybackTarget =
  | {kind: 'mediaFile'; mediaFileId: string; name: string}
  | {kind: 'media'; mediaId: string; name: string};

/**
 * One step of playing a Media: the Media File playing, its subtitle line, and the moves on either
 * side of it.
 */
export interface PlaybackStep {
  /** The Media File playing: the one picked by the Player's moves, else the Media's first */
  mediaFile: PlaybackMediaFile;
  /** The line under the Player's title, such as "S06E15 · Part 2", or null for a Movie in one file */
  subtitle: string | null;
  /** The next Media File, else the next TV Show Episode, or undefined after the last of both */
  next?: PlaybackTarget;
  /** The previous Media File, else the previous TV Show Episode, or undefined before the first */
  previous?: PlaybackTarget;
}

/** Joins the names of the Parts a Media File holds, in watching order. */
function formatMediaFileParts(
  parts: readonly PlaybackPart[],
  partName: (part: PlaybackPart) => string,
): string {
  // i18next-instrument-ignore: a separator, the same in every language
  return parts.map(part => partName(part)).join(', ');
}

/**
 * Returns the step the Player is on for a Media: the Media File playing, the line under its title
 * (with `partName` naming a Part in the app's language), and the next and previous moves. Returns
 * undefined when the Playback has no Media File.
 */
export function playbackStep(
  playback: Playback,
  pickedMediaFileId: string | null,
  partName: (part: PlaybackPart) => string,
): PlaybackStep | undefined {
  const pickedIndex =
    pickedMediaFileId === null
      ? -1
      : playback.media_files.findIndex(file => file.media_file_id === pickedMediaFileId);
  const playingIndex = pickedIndex === -1 ? 0 : pickedIndex;
  const mediaFile = playback.media_files[playingIndex];
  if (mediaFile === undefined) {
    return undefined;
  }

  const nextFile = playback.media_files[playingIndex + 1];
  const next: PlaybackTarget | undefined =
    nextFile !== undefined
      ? {
          kind: 'mediaFile',
          mediaFileId: nextFile.media_file_id,
          name: formatMediaFileParts(nextFile.parts, partName),
        }
      : playback.next_episode === null
        ? undefined
        : {
            kind: 'media',
            mediaId: playback.next_episode.id,
            name: episodeCode(playback.next_episode),
          };

  const previousFile = playback.media_files[playingIndex - 1];
  const previous: PlaybackTarget | undefined =
    previousFile !== undefined
      ? {
          kind: 'mediaFile',
          mediaFileId: previousFile.media_file_id,
          name: formatMediaFileParts(previousFile.parts, partName),
        }
      : playback.previous_episode === null
        ? undefined
        : {
            kind: 'media',
            mediaId: playback.previous_episode.id,
            name: episodeCode(playback.previous_episode),
          };

  const names: string[] = [];
  if (playback.media.number_in_group !== null) {
    names.push(episodeCode(playback.media));
  }
  // A Media in one Media File already holds every Part of it, so its Parts need no name
  if (playback.media_files.length > 1) {
    names.push(formatMediaFileParts(mediaFile.parts, partName));
  }

  return {
    mediaFile,
    // i18next-instrument-ignore: a separator, the same in every language
    subtitle: names.length === 0 ? null : names.join(' · '),
    next,
    previous,
  };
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

/** A move to the next or previous Media File or TV Show Episode, with the name its button shows. */
export interface PlaybackMove {
  /** What the move opens, such as "S06E16", "Part 2" or "Main Card" */
  name: string;
  /** Opens that Media File or TV Show Episode */
  play: () => void;
}

/** The Player's stream, titles and moves, from `usePlayerPlayback`. */
export interface PlayerPlayback {
  /** The stream to play, while it loads, once it's ready, and when it can't be played */
  stream: PlayerStream;
  /** Such as "Friends" */
  title: string;
  /** Such as "S06E15 · Part 2", or none for a Movie in one Media File */
  subtitle: string | null;
  /** Moves to the next Media File, else the next TV Show Episode, or none after the last of both */
  next?: PlaybackMove;
  /** Moves to the previous Media File, else the previous TV Show Episode, or none before the first */
  previous?: PlaybackMove;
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
  const pickedMediaFileId = picked.mediaId === mediaId ? picked.mediaFileId : null;
  if (picked.mediaId !== mediaId) {
    setPicked({mediaId, mediaFileId: null});
  }

  const namePart = (part: PlaybackPart) =>
    part.name ?? t($ => $.core.player.part, {number: part.number});
  const step =
    playback.data === undefined
      ? undefined
      : playbackStep(playback.data, pickedMediaFileId, namePart);

  // A move plays another Media File here, and leaves another Media to the app
  const playbackMove = (target?: PlaybackTarget): PlaybackMove | undefined => {
    if (target === undefined) {
      return undefined;
    }
    if (target.kind === 'mediaFile') {
      return {
        name: target.name,
        play: () => {
          setPicked({mediaId, mediaFileId: target.mediaFileId});
        },
      };
    }
    return {
      name: target.name,
      play: () => {
        navigation.openMedia(target.mediaId);
      },
    };
  };

  const next = playbackMove(step?.next);
  const previous = playbackMove(step?.previous);

  let stream: PlayerStream;
  if (playback.isPending) {
    stream = {status: 'loading'};
  } else if (step === undefined) {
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
      mediaFileId: step.mediaFile.media_file_id,
      url: absoluteStreamUrl(step.mediaFile.stream_url),
    };
  }

  return {
    stream,
    title: playback.data?.content.title ?? '',
    subtitle: step?.subtitle ?? null,
    next,
    previous,
    // After the last Media File and TV Show Episode, the Player closes
    handleMediaFileEnded: next?.play ?? navigation.close,
  };
}

/** The Player's one reload after an error stops the video, from `useStreamRetry`. */
export interface StreamRetry {
  /** The number of times an error made the Player reload the stream: 0, then 1 */
  count: number;
  /** The second the video stopped at, which a reloaded stream plays from */
  resumeAt: number;
  /** The message the Player shows once a reload didn't get past the error, or null until then */
  errorMessage: string | null;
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
    errorMessage: hasFailed ? t($ => $.core.player.playFailed) : null,
    handleProgress,
    handleError,
  };
}
