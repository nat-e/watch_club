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
  type RecommendedContent,
} from '@watchclub/api';
import {useCallback, useRef, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {mediaQuery} from '../contents/media';
import {availabilityQuery} from '../requests/requests';

/** The Content Types the Player plays. TV Shows and Sports Events come with their own tickets */
const PLAYABLE_CONTENT_TYPES: readonly ContentType[] = ['movie'];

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
  // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
  return queryOptions(getPlaybackOptions({path: {media_id: mediaId}}));
}

/**
 * Returns the Media that Play opens for the Content, or undefined while it loads, for a Content
 * the Player doesn't play yet, and for one no Media File holds a Part of.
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
  return media.find(item => item.is_in_library);
}

/** The moves the Player leaves to the app, which knows its screens. */
export interface PlayerNavigation {
  /** Leaves the Player, such as when the Media ends */
  close: () => void;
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
  /** Plays what comes after the Media File that ended, or closes the Player */
  handleMediaFileEnded: () => void;
}

/**
 * Returns what the Player shows and does while it plays the Media: the Media File playing, its
 * stream URL and titles, and what happens when it ends. The app passes how it closes the Player,
 * and only draws the rest.
 */
export function usePlayerPlayback(mediaId: string, navigation: PlayerNavigation): PlayerPlayback {
  const {t} = useTranslation('core');
  const playback = useQuery(playbackQuery(mediaId));
  const streamUrl = playback.data?.media_files[0]?.stream_url;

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

  return {
    stream,
    title: playback.data?.content.title ?? '',
    subtitle: null,
    // A Movie plays as one file: the Player closes when it ends
    handleMediaFileEnded: navigation.close,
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
