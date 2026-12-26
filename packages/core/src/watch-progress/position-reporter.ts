/**
 * The position reporter: saves how far the User is in the Media File they're playing, so that they
 * can resume it, on any device. The Player tells it what its video does, and it decides what to
 * save.
 */
import {hasCode, type PlayerPosition, recordPosition} from '@watchclub/api';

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
}

/** The video whose position a reporter saves. */
interface ReportedVideo {
  /** The ID of the Player that plays it, whose reports the API refuses once the User plays elsewhere */
  screenId: string;
  mediaFileId: string;
  /** The second it starts at */
  startAt: number;
  /** The second its Credits start at, or undefined when WatchClub didn't find them */
  creditsStart?: number;
}

/**
 * Returns the reporter of the video of a Media File. It calls `onPlayingElsewhere` when the API
 * refuses a report because the User plays in another Player.
 */
export function createPositionReporter(
  {screenId, mediaFileId, startAt, creditsStart = Infinity}: ReportedVideo,
  onPlayingElsewhere: () => void,
): PositionReporter {
  let position = startAt;
  let reportedPosition = startAt;
  let sending: Promise<void> | null = null;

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
      const body: PlayerPosition = {
        // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
        screen_id: screenId,
        media_file_id: mediaFileId,
        position_seconds: position,
        // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
      };
      // Resolves when it fails too: other failures stay silent, as the next report replaces it
      const {error} = await recordPosition({
        body,
        // Lets the last report finish once the tab is closed
        keepalive: true,
      });
      if (hasCode(error, 'playing_elsewhere')) {
        // Reporting again at once would only restart what it reloads
        onPlayingElsewhere();
        break;
      }
    } while (isWorthReporting());
    sending = null;
  }

  function savePosition(): Promise<void> {
    if (sending === null && isWorthReporting()) {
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
  };
}
