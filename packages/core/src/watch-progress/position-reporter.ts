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
  /** Takes the video's position, in seconds, and saves it every 10 seconds of video */
  handleTimeUpdate: (seconds: number) => void;
  /**
   * Saves the position unless it barely moved, and resolves once it reached the API, or failed.
   * `force` saves it however little it moved, such as just past the start of the Credits
   */
  savePosition: (options?: {force?: boolean}) => Promise<void>;
}

/** The video whose position a reporter saves. */
interface ReportedVideo {
  /** The ID of the Player that plays it, whose reports the API refuses once the User plays elsewhere */
  screenId: string;
  mediaFileId: string;
  /** The second it starts at */
  startAt: number;
}

/**
 * Returns the reporter of the video of a Media File. It calls `onPlayingElsewhere` when the API
 * refuses a report because the User plays in another Player.
 */
export function createPositionReporter(
  {screenId, mediaFileId, startAt}: ReportedVideo,
  onPlayingElsewhere: () => void,
): PositionReporter {
  let position = startAt;
  let reportedPosition = startAt;
  let sending: Promise<void> | null = null;
  /** Whether the position has to be sent however little it moved */
  let isForced = false;

  function hasMovedBy(seconds: number): boolean {
    return Math.abs(position - reportedPosition) >= seconds;
  }

  /**
   * Sends the position, then the latest one if it moved meanwhile. One report at a time, so that an
   * old position can't replace a newer one, and a slow network doesn't pile them up.
   */
  async function sendLatestPosition(): Promise<void> {
    do {
      isForced = false;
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
    } while (isForced || hasMovedBy(MIN_MOVE_SECONDS));
    sending = null;
    isForced = false;
  }

  function savePosition({force = false}: {force?: boolean} = {}): Promise<void> {
    // The report on its way can already have it
    if (force && (sending === null || position !== reportedPosition)) {
      isForced = true;
    }
    if (sending === null && (isForced || hasMovedBy(MIN_MOVE_SECONDS))) {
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
      if (hasMovedBy(REPORT_EVERY_SECONDS)) {
        void savePosition();
      }
    },
    savePosition,
  };
}
