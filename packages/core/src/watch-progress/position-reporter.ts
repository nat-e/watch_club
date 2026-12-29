/**
 * The position reporter: saves how far the User is in the Media File they're playing, so that they
 * can resume it, on any device. The Screen tells it what its video does, and it decides what to
 * save. Without React, as the TV's code uses it too.
 */
import {client, hasCode, type Marker, recordPosition, type ScreenPosition} from '@watchclub/api';
import {creditsStartOf} from '../playback/credits';

/** The seconds the video moves between two reports: at most what a crash loses. */
const REPORT_EVERY_SECONDS = 10;

/** The shortest move worth a report, in seconds: a video that didn't play has nothing to save. */
const MIN_MOVE_SECONDS = 1;

/** The position of a video, which it saves as it plays. */
export interface PositionReporter {
  /** Returns the video's last position, in seconds, or the one it starts at until it plays */
  position: () => number;
  /**
   * Takes the video's position, in seconds, and saves it every 10 seconds of video, and as its Credits
   * start, which makes the Media Watched
   */
  handleTimeUpdate: (seconds: number) => void;
  /** Saves the position unless it barely moved, and resolves once it reached the API, or failed */
  savePosition: () => Promise<void>;
  /**
   * Saves the position even when it didn't move, and resolves with whether this Screen still has the
   * User's Playback Session: it does when the API can't say
   */
  hasSession: () => Promise<boolean>;
}

/** The video whose position a reporter saves. */
interface ReportedVideo {
  /** The token of the Screen that plays it, whose reports the API refuses once the User plays elsewhere */
  screenToken: string;
  mediaFileId: string;
  /** The second it starts at */
  startAt: number;
  /** The parts of it that WatchClub found, such as its Credits */
  markers: Marker[];
  /**
   * Whether the last report has to finish once the page is closed, as for a tab. Not on a TV: Chrome
   * before version 81 refuses `keepalive` for a request to another origin
   */
  keepalive: boolean;
}

/**
 * Returns the reporter of the video of a Media File. It calls `onPlayingElsewhere` when the API
 * refuses a report because the User plays on another Screen, and then reports nothing more. It only
 * reports to the Instance that the app is signed in to now, which gave the Screen its token.
 */
export function createPositionReporter(
  {screenToken, mediaFileId, startAt, markers, keepalive}: ReportedVideo,
  onPlayingElsewhere: () => void,
): PositionReporter {
  // The last report leaves as the Player closes, which can be once the app signed in to another Instance
  const {baseUrl} = client.getConfig();
  const creditsStart = creditsStartOf(markers) ?? Infinity;
  let position = startAt;
  let reportedPosition = startAt;
  let sending: Promise<void> | null = null;
  let isRefused = false;

  function hasMovedBy(seconds: number): boolean {
    return Math.abs(position - reportedPosition) >= seconds;
  }

  /** Returns whether the video reached its Credits since the last report. */
  function hasReachedCredits(): boolean {
    return reportedPosition < creditsStart && position >= creditsStart;
  }

  /** Returns whether the last report is too far from the position to resume or finish the Media with. */
  function isWorthReporting(): boolean {
    return hasReachedCredits() || hasMovedBy(MIN_MOVE_SECONDS);
  }

  /**
   * Sends the position, then the latest one if it moved meanwhile. One report at a time, so that an
   * old position can't replace a newer one, and a slow network doesn't pile them up.
   */
  async function sendLatestPosition(): Promise<void> {
    do {
      reportedPosition = position;
      const body: ScreenPosition = {
        // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
        media_file_id: mediaFileId,
        position_seconds: position,
        // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
      };
      // Resolves when it fails too: other failures stay silent, as the next report replaces it
      const {error} = await recordPosition({baseUrl, auth: screenToken, body, keepalive});
      if (hasCode(error, 'playing_elsewhere')) {
        isRefused = true;
        onPlayingElsewhere();
      }
    } while (!isRefused && isWorthReporting());
    sending = null;
  }

  function savePosition(): Promise<void> {
    if (sending === null && !isRefused && isWorthReporting()) {
      sending = sendLatestPosition();
    }
    return sending ?? Promise.resolve();
  }

  return {
    position: () => position,
    handleTimeUpdate: seconds => {
      // A video says 0 until it moves to where it starts, which would lose where the User stopped
      if (seconds > 0) {
        position = seconds;
      }
      if (hasReachedCredits() || hasMovedBy(REPORT_EVERY_SECONDS)) {
        void savePosition();
      }
    },
    savePosition,
    hasSession: async () => {
      // One on its way can be from before another Screen took the session
      await sending;
      if (!isRefused) {
        sending ??= sendLatestPosition();
        await sending;
      }
      return !isRefused;
    },
  };
}
