/**
 * The Player: what each app shows while a User watches a Media, and what its controls do. Both apps
 * draw it and leave the rules here.
 */
import {queryOptions, useQuery, useQueryClient} from '@tanstack/react-query';
import {
  client,
  getPlaybackOptions,
  hasCode,
  type Playback,
  type PlaybackEpisode,
  type PlaybackMediaFile,
  type PlaybackPart,
} from '@watchclub/api';
import {useCallback, useEffect, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {episodeCode} from '../contents/media';
import {createPositionReporter} from '../watch-progress/position-reporter';
import {reloadWatchProgress} from '../watch-progress/watch-progress';

/**
 * Returns the URL a player streams the Media File from: the API's, as the mobile app's player
 * only takes whole URLs, where the web app's reads the server's own path.
 */
function absoluteStreamUrl(path: string): string {
  const instanceUrl = client.getConfig().baseUrl;
  return instanceUrl === undefined ? path : new URL(path, instanceUrl).toString();
}

/** Returns the query of what the Player plays for a Media: its Media Files, with their stream URLs. */
function playbackQuery(mediaId: string) {
  return queryOptions({
    // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
    ...getPlaybackOptions({path: {media_id: mediaId}}),
    // Never read again while the Player plays it, even when the changes stream reopens: each answer
    // carries its own stream tokens, and a new one would start the Media File over
    staleTime: 'static',
    // Forgotten once the Player closes, so that opening the Media again reads where the User
    // stopped
    gcTime: 0,
  });
}

/** The moves the Player leaves to the app, which knows its screens. */
export interface PlayerNavigation {
  /** Opens another Media in the Player, such as the next TV Show Episode */
  openMedia: (mediaId: string) => void;
  /** Leaves the Player, such as when the Media ends */
  close: () => void;
}

/**
 * A destination the Player moves to: another Media File of the Media, another Media, or a TV Show
 * Episode that isn't in the Library, which it stops before.
 */
export type PlaybackTarget =
  | {kind: 'mediaFile'; mediaFileId: string; name: string}
  | {kind: 'media'; mediaId: string; name: string}
  | {kind: 'missingEpisode'; name: string};

/**
 * One step of playing a Media: the Media File playing, its subtitle line, and the moves on either
 * side of it.
 */
export interface PlaybackStep {
  /**
   * The Media File playing: the one picked by the Player's moves, else the one the User resumes,
   * else the Media's first
   */
  mediaFile: PlaybackMediaFile;
  /** The second it starts at: where the User stopped when they open the Media, else 0 */
  startAt: number;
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
  // Moving between the Media Files starts each from its beginning
  const start = pickedMediaFileId === null ? playback.start : null;
  const playingMediaFileId = pickedMediaFileId ?? start?.media_file_id;
  const foundIndex = playback.media_files.findIndex(
    file => file.media_file_id === playingMediaFileId,
  );
  const playingIndex = Math.max(foundIndex, 0);
  const mediaFile = playback.media_files[playingIndex];
  if (mediaFile === undefined) {
    return undefined;
  }

  const playbackTarget = ({
    file,
    episode,
  }: {
    file?: PlaybackMediaFile;
    episode: PlaybackEpisode | null;
  }): PlaybackTarget | undefined => {
    if (file !== undefined) {
      return {
        kind: 'mediaFile',
        mediaFileId: file.media_file_id,
        name: formatMediaFileParts(file.parts, partName),
      };
    }
    if (episode !== null) {
      const name = episodeCode(episode);
      return episode.is_in_library
        ? {kind: 'media', mediaId: episode.id, name}
        : {kind: 'missingEpisode', name};
    }
    return undefined;
  };

  const next = playbackTarget({
    file: playback.media_files[playingIndex + 1],
    episode: playback.next_episode,
  });
  const previous = playbackTarget({
    file: playback.media_files[playingIndex - 1],
    episode: playback.previous_episode,
  });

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
    startAt: start?.position_seconds ?? 0,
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
  | ReadyStream;

/** The stream of a Media File the Player can play. */
export interface ReadyStream {
  status: 'ready';
  /**
   * Its master playlist, with a stream token that changes each time the Player opens a Media, so
   * each app keys its player on it
   */
  url: string;
  mediaFileId: string;
  /** The second it starts at: where the User stopped, else 0 */
  startAt: number;
  /** The Content it's from, whose Watch Progress it moves */
  contentId: string;
}

/** A move to the next or previous Media File or TV Show Episode, with the name its button shows. */
export interface PlaybackMove {
  /** The destination's label, such as "S06E16", "Part 2" or "Main Card" */
  name: string;
  /**
   * Opens that Media File or TV Show Episode, or null when the Episode isn't in the Library: the
   * button then shows as disabled
   */
  play: (() => void) | null;
  /** The reason the button is disabled, or null when it isn't */
  missingEpisodeMessage: string | null;
}

/** The Player's stream, titles and moves, from `usePlayerPlayback`. */
export interface PlayerPlayback {
  /** The stream to play, while it loads, once it's ready, and when it can't be played */
  stream: PlayerStream;
  /** Such as "Corner Booth" */
  title: string;
  /** Such as "S06E15 · Part 2", or none for a Movie in one Media File */
  subtitle: string | null;
  /** The move to the next Media File, else the next TV Show Episode, or undefined after the last of both */
  next?: PlaybackMove;
  /** The move to the previous Media File, else the previous TV Show Episode, or undefined before the first */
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
  // Media starts where its User stopped, even one the Player played before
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
    const {name} = target;
    switch (target.kind) {
      case 'mediaFile':
        return {
          name,
          play: () => {
            setPicked({mediaId, mediaFileId: target.mediaFileId});
          },
          missingEpisodeMessage: null,
        };
      case 'media':
        return {
          name,
          play: () => {
            navigation.openMedia(target.mediaId);
          },
          missingEpisodeMessage: null,
        };
      case 'missingEpisode':
        return {
          name,
          play: null,
          missingEpisodeMessage: t($ => $.core.contents.episodeMissing, {episode: name}),
        };
    }
  };

  const next = playbackMove(step?.next);
  const previous = playbackMove(step?.previous);

  let stream: PlayerStream;
  if (playback.isPending) {
    stream = {status: 'loading'};
  } else if (playback.data === undefined || step === undefined) {
    // Anything but a video we don't have is worth trying again
    const isMissing = hasCode(playback.error, 'not_in_library');
    stream = {
      status: 'failed',
      message: isMissing ? t($ => $.core.player.notFound) : t($ => $.core.player.playFailed),
    };
  } else {
    stream = {
      status: 'ready',
      mediaFileId: step.mediaFile.media_file_id,
      url: absoluteStreamUrl(step.mediaFile.stream_url),
      startAt: step.startAt,
      contentId: playback.data.content.id,
    };
  }

  return {
    stream,
    title: playback.data?.content.title ?? '',
    subtitle: step?.subtitle ?? null,
    next,
    previous,
    // After the last Media File and TV Show Episode, or before a missing one, the Player closes
    handleMediaFileEnded: next?.play ?? navigation.close,
  };
}

/** The stream as it plays, from `useStreamPlayback`. */
export interface StreamPlayback {
  /** The number of times an error made the Player reload the stream: 0, then 1 */
  reloadCount: number;
  /** The second to play the stream from: its start, then the position an error stopped it at */
  startAt: number;
  /** The message the Player shows once a reload didn't get past the error, or null until then */
  errorMessage: string | null;
  /** Takes the video's position, in seconds, as it plays */
  handleTimeUpdate: (seconds: number) => void;
  /** Saves the video's position now, such as when it pauses or the app is hidden */
  savePosition: () => void;
  /** Reloads the stream once from the position it stopped at, then shows the error */
  handleError: () => void;
}

/**
 * Returns what the Player does as a stream plays, until the calling component unmounts. It saves
 * the User's position, then reloads what shows their progress once they leave. When an error stops
 * the video, it reloads the stream once, then shows the error. The app tells it what its player
 * does, and reloads that player when `reloadCount` goes up.
 */
export function useStreamPlayback({mediaFileId, startAt, contentId}: ReadyStream): StreamPlayback {
  const {t} = useTranslation('core');
  const queryClient = useQueryClient();
  // It holds the video's position, which changes too often to draw
  const [reporter] = useState(() => createPositionReporter(mediaFileId, startAt));
  const [playing, setPlaying] = useState({reloadCount: 0, startAt, hasFailed: false});

  const handleError = useCallback(() => {
    const stoppedAt = reporter.position();
    setPlaying(last =>
      last.reloadCount === 0
        ? {reloadCount: 1, startAt: stoppedAt, hasFailed: false}
        : {...last, hasFailed: true},
    );
  }, [reporter]);

  useEffect(
    () => () => {
      // Not before the last position is saved, or it would show the one before
      void reporter.savePosition().then(() => reloadWatchProgress(queryClient, contentId));
    },
    [reporter, queryClient, contentId],
  );

  return {
    reloadCount: playing.reloadCount,
    startAt: playing.startAt,
    errorMessage: playing.hasFailed ? t($ => $.core.player.playFailed) : null,
    handleTimeUpdate: reporter.handleTimeUpdate,
    savePosition: reporter.savePosition,
    handleError,
  };
}
