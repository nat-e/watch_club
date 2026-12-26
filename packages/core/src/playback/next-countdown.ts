/**
 * The countdown to the next Media File: as the Credits start, or as the video ends, the Player warns
 * the User for 5 seconds of video, then moves on unless they cancel. Each app says where the video is
 * and draws the prompt.
 */
import type {Marker} from '@watchclub/api';
import {useEffect, useEffectEvent, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {creditsStartOf} from './markers';
import type {PlaybackMove, StreamPlayback} from './player';

/** The length of the countdown, in seconds of video. */
const COUNTDOWN_SECONDS = 5;

/**
 * The longest move forward that's the video playing on, in seconds: over it, the User jumped. The
 * phone's player says where it is every second.
 */
const LONGEST_STEP_SECONDS = 2;

/** The move to the next Media File that the Player makes by itself. */
export interface AutomaticNext {
  /**
   * The move to count down to, or null without one, or once the User canceled it. `play` takes the
   * position of the video, in seconds, and saves it before it moves on
   */
  move: {name: string; play: (positionSeconds: number) => void} | null;
  /** Keeps the Player on the Media File playing, even once it ends */
  cancel: () => void;
  /**
   * Takes the end of the video: moves on or closes the Player, unless the User canceled. Returns
   * whether the Player stayed on the ended video
   */
  handleEnded: () => boolean;
}

/**
 * Returns the move for the Media File playing, for as long as the calling component is mounted.
 */
export function useAutomaticNext({
  next,
  handleMediaFileEnded,
  handleTimeUpdate,
  savePosition,
}: {
  /** The move to the next Media File, or undefined after the last */
  next?: PlaybackMove;
  /** Plays what comes after the Media File that ended, or closes the Player */
  handleMediaFileEnded: () => void;
  handleTimeUpdate: StreamPlayback['handleTimeUpdate'];
  savePosition: StreamPlayback['savePosition'];
}): AutomaticNext {
  const [isCanceled, setIsCanceled] = useState(false);
  const playNext = next?.play ?? null;

  return {
    move:
      next === undefined || playNext === null || isCanceled
        ? null
        : {
            name: next.name,
            play: positionSeconds => {
              // The browser can be late to say where the video is, such as just after a jump
              handleTimeUpdate(positionSeconds);
              savePosition();
              playNext();
            },
          },
    cancel: () => {
      setIsCanceled(true);
    },
    handleEnded: () => {
      if (!isCanceled) {
        handleMediaFileEnded();
      }
      return isCanceled;
    },
  };
}

/** A countdown, at a position of the video. */
export interface Countdown {
  /** The second of the video it started at */
  startedAt: number;
  /** The second of the video it's at */
  position: number;
  /** The part of the countdown that's over, from 0 to 1, when the Player moves on */
  progress: number;
}

/** The video that the countdown follows. */
export interface CountedVideo {
  markers: Marker[];
  /** The length of the video, or 0 until it loads */
  durationSeconds: number;
}

/**
 * Returns the countdown at this position, or null outside of it. `last` is the one at the position
 * before, which it goes on from unless the video jumped. At the same position, it's `last` itself.
 */
export function countdownAt(
  last: Countdown | null,
  positionSeconds: number,
  {markers, durationSeconds}: CountedVideo,
): Countdown | null {
  const creditsStart = creditsStartOf(markers) ?? Infinity;
  const firstSecond = Math.min(creditsStart, durationSeconds - COUNTDOWN_SECONDS);
  if (!(durationSeconds > 0) || positionSeconds < firstSecond) {
    return null;
  }

  const position = Math.min(positionSeconds, durationSeconds);
  if (position === last?.position) {
    return last;
  }

  const goesOn =
    last !== null && position > last.position && position - last.position <= LONGEST_STEP_SECONDS;
  const startedAt = goesOn ? last.startedAt : position;
  const endsAt = Math.min(startedAt + COUNTDOWN_SECONDS, durationSeconds);
  // At the end of the video, there may be no second left to divide by
  const progress = position >= endsAt ? 1 : (position - startedAt) / (endsAt - startedAt);
  return {startedAt, position, progress};
}

/** The prompt that the Player shows as it counts down. */
export interface NextCountdown {
  /** The text of the button that plays the next Media File, such as "Play S01E07" */
  label: string;
  /** The text that screen readers say once, such as "S01E07 starts in a few seconds" */
  announcement: string;
  /** The part of the countdown that's over, from 0 to 1 */
  progress: number;
  play: () => void;
  cancel: () => void;
}

/**
 * Returns the prompt to show at this position, or null, and moves on once the countdown is over. It
 * only counts while the User sees it: `video` is null while they can't, which stops it, and it then
 * starts again from 5 seconds.
 */
export function useNextCountdown(
  {move, cancel}: AutomaticNext,
  video: (CountedVideo & {positionSeconds: number}) | null,
): NextCountdown | null {
  const {t} = useTranslation('core');
  const [last, setLast] = useState<Countdown | null>(null);
  const countdown =
    move === null || video === null ? null : countdownAt(last, video.positionSeconds, video);
  if (countdown !== last) {
    setLast(countdown);
  }

  // Once, whatever else the Player draws until the next Media File plays
  const isOver = countdown?.progress === 1;
  const moveOn = useEffectEvent(() => {
    if (countdown !== null) {
      move?.play(countdown.position);
    }
  });
  useEffect(() => {
    if (isOver) {
      moveOn();
    }
  }, [isOver]);

  if (move === null || countdown === null) {
    return null;
  }
  return {
    label: t($ => $.core.player.playTarget, {name: move.name}),
    announcement: t($ => $.core.player.nextStarting, {name: move.name}),
    progress: countdown.progress,
    play: () => {
      move.play(countdown.position);
    },
    cancel,
  };
}
