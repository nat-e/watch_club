/**
 * The position reporter: saves how far the User is in the Media File they're playing, so that they
 * can resume it, on any device. Each app tells it what its player does, and it decides what to save.
 */
import {useQueryClient} from '@tanstack/react-query';
import * as api from '@watchclub/api';
import {useEffect, useState} from 'react';
import {reloadWatchProgress} from './watch-progress';

/**
 * How far the video moves between two reports, in seconds: at most what a crash loses. A jump of as
 * much is reported at once.
 */
const REPORT_EVERY_SECONDS = 10;

/** The shortest move worth a report, in seconds: a video that didn't play has nothing to save. */
const MIN_MOVE_SECONDS = 1;

/** Saves how far the User is in one Media File. */
export interface PositionReporter {
  /** Takes where the video is, in seconds, and saves it every 10 seconds of video */
  handleProgress: (seconds: number) => void;
  /** Saves that the User played the whole video, which lasts this many seconds */
  handleEnded: (durationSeconds: number) => void;
  /** Saves where the video is now, unless it barely moved: when it pauses, or the app is hidden */
  report: () => void;
  /** Resolves once every report so far has reached the API, or failed */
  waitForReports: () => Promise<void>;
}

/** Returns the reporter of a Media File, which the video starts at `startAt` seconds. */
export function createPositionReporter(mediaFileId: string, startAt: number): PositionReporter {
  let position = startAt;
  let reportedPosition = startAt;
  let lastReport: Promise<void> = Promise.resolve();

  /** Saves the position. A report that fails stays silent, as the next one replaces it. */
  function sendReport() {
    reportedPosition = position;
    const body: api.PlayerPosition = {
      // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
      position_seconds: position,
    };
    // One at a time, so that an old position can't replace a newer one. A tab that closes in the
    // few milliseconds that another report takes loses the last seconds
    lastReport = lastReport.then(async () => {
      await api.recordPosition({
        // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
        path: {media_file_id: mediaFileId},
        body,
        // Lets the last report finish once the tab is closed
        keepalive: true,
      });
    });
  }

  function report() {
    if (Math.abs(position - reportedPosition) >= MIN_MOVE_SECONDS) {
      sendReport();
    }
  }

  return {
    handleProgress: seconds => {
      // A video says 0 until it moves to where it starts, which would lose where the User stopped
      if (seconds > 0) {
        position = seconds;
      }
      if (Math.abs(position - reportedPosition) >= REPORT_EVERY_SECONDS) {
        sendReport();
      }
    },
    handleEnded: durationSeconds => {
      // Rounded up, as a player's duration can fall just short of the file's: the API stops at its end
      position = Math.ceil(durationSeconds);
      sendReport();
    },
    report,
    waitForReports: () => lastReport,
  };
}

/**
 * Returns the reporter of the Media File that the calling component plays, from where it mounts to
 * where it unmounts: leaving saves the position, then reloads what shows the User's progress in the
 * Content.
 */
export function usePositionReporter({
  contentId,
  mediaFileId,
  startAt,
}: {
  contentId: string;
  mediaFileId: string;
  startAt: number;
}): PositionReporter {
  const queryClient = useQueryClient();
  const [reporter] = useState(() => createPositionReporter(mediaFileId, startAt));

  useEffect(
    () => () => {
      reporter.report();
      // Not before the last position is saved, or it would show the one before
      void reporter.waitForReports().then(() => reloadWatchProgress(queryClient, contentId));
    },
    [reporter, queryClient, contentId],
  );

  return reporter;
}
