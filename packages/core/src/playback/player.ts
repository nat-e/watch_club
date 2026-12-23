/**
 * The Player: what each app shows while a User watches a Media File, and what its controls do. Both apps
 * draw it and leave the rules here.
 */
import {useQueryClient} from '@tanstack/react-query';
import {client, hasCode, type NeighboringFile, type Playback} from '@watchclub/api';
import {useCallback, useEffect, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {episodesCode} from '../contents/episode-code';
import {reloadPlaybackSession, usePlayMediaFile} from '../playback-sessions/playback-session';
import {createPositionReporter} from '../watch-progress/position-reporter';
import {reloadWatchProgress} from '../watch-progress/watch-progress';
import {mediaSubtitle, partNames} from './titles';

/**
 * Returns the URL a player streams the Media File from: the API's, as the mobile app's player
 * only takes whole URLs, where the web app's reads the server's own path.
 */
function absoluteStreamUrl(path: string): string {
  const instanceUrl = client.getConfig().baseUrl;
  return instanceUrl === undefined ? path : new URL(path, instanceUrl).toString();
}

/** The moves the Player leaves to the app, which knows its screens. */
export interface PlayerNavigation {
  /** Opens another Media File in the Player, such as the next TV Show Episode's */
  openMediaFile: (mediaFileId: string) => void;
  /** Leaves the Player, such as when nothing follows the video */
  close: () => void;
}

/** The stream of the Media File playing: how far it got, and what the Player draws of it. */
export type PlayerStream =
  | {status: 'loading'}
  | {
      status: 'failed';
      /** The message the Player shows when it can't play the Media File */
      message: string;
    }
  /** The User is on a TV, which plays the Media File instead: the app opens the Remote */
  | {status: 'onTv'}
  /** The User plays in another Player since, so this one says so and stops */
  | {status: 'playingElsewhere'}
  | ReadyStream;

/** The stream of a Media File the Player can play. */
export interface ReadyStream {
  status: 'ready';
  /**
   * Its master playlist, with a stream token that changes each time the Player opens a Media File, so
   * each app keys its player on it
   */
  url: string;
  mediaFileId: string;
  /** The second it starts at: where the User stopped, else 0 */
  startAt: number;
  /** The Content it's from, whose Watch Progress it moves */
  contentId: string;
  /** The Player's own ID, which it saves the position with */
  screenId: string;
}

/** A move to the next or previous Media File, with the name its button shows. */
export interface PlaybackMove {
  /** The destination's label, such as "S06E16", "Part 2" or "Main Card" */
  name: string;
  /**
   * Opens that Media File, or null for a TV Show Episode that isn't in the Library: the button then
   * shows as disabled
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
  /** Such as "S06E15 · Part 2", or null for a Movie in one Media File */
  subtitle: string | null;
  /** The move to the next Media File, or undefined after the last */
  next?: PlaybackMove;
  /** The move to the previous Media File, or undefined before the first */
  previous?: PlaybackMove;
  /** Plays what comes after the Media File that ended, or closes the Player */
  handleMediaFileEnded: () => void;
}

/**
 * Plays the Media File, and returns what the Player shows and does meanwhile: its stream URL and
 * titles, and the moves to the ones around it, which the API names. The app passes how it opens
 * another Media File and closes the Player, and only draws the rest.
 */
export function usePlayerPlayback(
  mediaFileId: string,
  navigation: PlayerNavigation,
): PlayerPlayback {
  const {t} = useTranslation('core');
  const played = usePlayMediaFile(mediaFileId);
  const playback = played.status === 'playing' ? played.playback : undefined;
  const numberedPart = (number: number) => t($ => $.core.player.part, {number});

  const playbackMove = (neighbor?: NeighboringFile | null): PlaybackMove | undefined => {
    if (playback === undefined || !neighbor) {
      return undefined;
    }
    const name = neighboringFileName(neighbor, playback, numberedPart);
    const {media_file_id} = neighbor;
    return media_file_id === null
      ? {
          name,
          play: null,
          missingEpisodeMessage: t($ => $.core.contents.episodeMissing, {episode: name}),
        }
      : {
          name,
          play: () => {
            navigation.openMediaFile(media_file_id);
          },
          missingEpisodeMessage: null,
        };
  };
  const next = playbackMove(playback?.next);

  let stream: PlayerStream;
  if (played.status === 'failed') {
    // Anything but a video we don't have is worth trying again
    stream = {
      status: 'failed',
      message: hasCode(played.error, 'not_in_library')
        ? t($ => $.core.player.notFound)
        : t($ => $.core.player.playFailed),
    };
  } else if (played.status === 'playing') {
    stream = {
      status: 'ready',
      mediaFileId,
      url: absoluteStreamUrl(played.playback.stream_url),
      startAt: played.playback.start_seconds,
      contentId: played.playback.content.id,
      screenId: played.screenId,
    };
  } else {
    stream = {status: played.status};
  }

  return {
    stream,
    title: playback?.content.title ?? '',
    subtitle:
      playback === undefined ? null : mediaSubtitle(playback.media, playback.parts, numberedPart),
    next,
    previous: playbackMove(playback?.previous),
    // After the last Media File, or before a missing TV Show Episode, the Player closes
    handleMediaFileEnded: next?.play ?? navigation.close,
  };
}

/**
 * Returns the name of the button that moves to the Media File before or after the one playing: its
 * Parts when they're of the same Media, such as "Main Card", else its TV Show Episodes, such as
 * "S06E16". A Media File that repeats the whole of a Movie or a Sports Event has neither: it gets the
 * Content's title.
 */
export function neighboringFileName(
  {media, parts}: NeighboringFile,
  playing: Playback,
  numberedPart: (number: number) => string,
): string {
  const isOfSameMedia = media.some(({id}) => playing.media.some(each => each.id === id));
  if (isOfSameMedia && parts.length > 0) {
    return partNames(parts, numberedPart);
  }
  return episodesCode(media) ?? playing.content.title;
}

/** The stream as it plays, from `useStreamPlayback`. */
export interface StreamPlayback {
  /** The number of times an error made the Player reload the stream: 0, then 1 */
  reloadCount: number;
  /** The second to play the stream from: its start, then the position an error stopped it at */
  startAt: number;
  /** The message the Player shows once a reload didn't get past the error, or null until then */
  errorMessage: string | null;
  /** Returns the video's position, in seconds, or the one it starts at until it plays */
  position: () => number;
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
export function useStreamPlayback({
  mediaFileId,
  startAt,
  contentId,
  screenId,
}: ReadyStream): StreamPlayback {
  const {t} = useTranslation('core');
  const queryClient = useQueryClient();
  // It holds the video's position, which changes too often to draw
  const [reporter] = useState(() =>
    createPositionReporter({screenId, mediaFileId, startAt}, () => {
      void reloadPlaybackSession(queryClient);
    }),
  );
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
    position: reporter.position,
    handleTimeUpdate: reporter.handleTimeUpdate,
    savePosition: reporter.savePosition,
    handleError,
  };
}
