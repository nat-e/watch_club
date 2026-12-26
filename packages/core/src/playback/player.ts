/**
 * The Player: what each app shows while a User watches a Media File, and what its controls do. Both apps
 * draw it and leave the rules here.
 */
import {useQueryClient} from '@tanstack/react-query';
import {apiUrl, type Marker, type NeighboringFile, type Playback} from '@watchclub/api';
import {useCallback, useEffect, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {episodesCode} from '../contents/episode-code';
import {partNames} from '../library/part-names';
import {reloadPlaybackSession, usePlayMediaFile} from '../playback-sessions/playback-session';
import {createPositionReporter} from '../watch-progress/position-reporter';
import {reloadWatchProgress} from '../watch-progress/watch-progress';
import {creditsStartOf} from './markers';
import {playFailureMessage} from './play-failure';
import {mediaSubtitle} from './titles';

/** The seconds that Back and Forward move the video by, in the Player and on the Remote. */
export const SKIP_SECONDS = 10;

/** The moves the Player leaves to the app, which knows its screens. */
export interface PlayerNavigation {
  /** Opens another Media File in the Player, such as the next TV Show Episode's */
  openMediaFile: (mediaFileId: string) => void;
  /** Leaves the Player, such as when nothing follows the video */
  close: () => void;
}

/** The Media File playing: how far it got, and what the Player draws of it. */
export type PlayerPlayback = {
  /** The Player's own ID, the same whichever Media File it moves to */
  screenId: string;
} & (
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
  | ReadyPlayback
);

/** A Media File the Player can play, with its titles and its moves. */
interface ReadyPlayback {
  status: 'ready';
  stream: ReadyStream;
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

/** The stream of a Media File the Player can play. */
export interface ReadyStream {
  /**
   * Its master playlist, with a stream token that changes each time the Player opens a Media File, so
   * each app keys its player on it
   */
  url: string;
  mediaFileId: string;
  /**
   * The second it starts at: the one the User asked for, else 0 once the Player moved to it, else
   * where the User stopped, or 0
   */
  startAt: number;
  /** The parts of its video that WatchClub found, by start, such as its Intro */
  markers: Marker[];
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

/**
 * Plays the Media File, and returns what the Player shows and does meanwhile: its stream URL and
 * titles, and the moves to the ones around it, which the API names. The app passes how it opens
 * another Media File and closes the Player, and only draws the rest.
 *
 * With `startAt`, such as the second of a Problem Report, the Media File starts there, even at 0,
 * rather than where the User stopped.
 */
export function usePlayerPlayback(
  mediaFileId: string,
  navigation: PlayerNavigation,
  startAt?: number,
): PlayerPlayback {
  const {t} = useTranslation('core');
  const played = usePlayMediaFile(mediaFileId);
  const {screenId} = played;
  if (played.status === 'failed') {
    return {screenId, status: 'failed', message: playFailureMessage(played.error, t)};
  }
  if (played.status !== 'playing') {
    return {screenId, status: played.status};
  }

  const {playback} = played;
  const numberedPart = (number: number) => t($ => $.core.player.part, {number});
  const playbackMove = (neighbor: NeighboringFile | null): PlaybackMove | undefined => {
    if (neighbor === null) {
      return undefined;
    }
    const name = neighboringFileName(neighbor, playback, numberedPart);
    const neighborId = neighbor.media_file_id;
    return neighborId === null
      ? {
          name,
          play: null,
          missingEpisodeMessage: t($ => $.core.contents.episodeMissing, {episode: name}),
        }
      : {
          name,
          play: () => {
            navigation.openMediaFile(neighborId);
          },
          missingEpisodeMessage: null,
        };
  };
  const next = playbackMove(playback.next);

  return {
    screenId,
    status: 'ready',
    stream: {
      mediaFileId,
      url: apiUrl(playback.stream_url),
      startAt: startAt ?? playback.start_seconds,
      markers: playback.markers,
      contentId: playback.content.id,
      screenId,
    },
    title: playback.content.title,
    subtitle: mediaSubtitle(playback.media, playback.parts, numberedPart),
    next,
    previous: playbackMove(playback.previous),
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
  markers,
  contentId,
  screenId,
}: ReadyStream): StreamPlayback {
  const {t} = useTranslation('core');
  const queryClient = useQueryClient();
  // It holds the video's position, which changes too often to draw
  const [reporter] = useState(() =>
    createPositionReporter(
      {screenId, mediaFileId, startAt, creditsStart: creditsStartOf(markers)},
      () => {
        void reloadPlaybackSession(queryClient);
      },
    ),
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

/**
 * Returns the position in a video, in seconds, that a URL's parameter gives, or undefined when it
 * isn't one, such as a negative number.
 */
export function parsePosition(value: unknown): number | undefined {
  // `Number` would take a blank text as 0
  const isText = typeof value === 'string' && value.trim() !== '';
  if (typeof value !== 'number' && !isText) {
    return undefined;
  }
  const seconds = Number(value);
  return Number.isFinite(seconds) && seconds >= 0 ? seconds : undefined;
}

/** Returns a position in a video as its clock shows it, such as "1:02:03" or "2:03". */
export function formatPosition(positionSeconds: number): string {
  const totalSeconds = Math.max(Math.floor(positionSeconds), 0);
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const seconds = String(totalSeconds % 60).padStart(2, '0');
  return hours === 0
    ? `${minutes}:${seconds}`
    : `${hours}:${String(minutes).padStart(2, '0')}:${seconds}`;
}
