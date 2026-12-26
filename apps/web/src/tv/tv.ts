/**
 * The TV's code. WatchClub's receiver page, `cast_receiver/index.html`, which Google Cast opens on
 * the TV, loads it from the Instance that casts, as one classic script at `/assets/js/tv.js`. It
 * defines `WatchClubTv`, with the two functions the page calls. Every Instance shares the page:
 * they, and the message they take, can't change.
 */
import type {TvReport} from '@watchclub/api';
import type {CastMessage} from '@watchclub/core/playback-sessions/cast-app';
import type {CastReceiverContext} from 'chromecast-caf-receiver/cast.framework';
import {connectScreen} from '@/lib/screen-connection';
import {createTvPlayer, type TvInstruction} from '@/tv/tv-player';

/** Stops what `start` started, or null while nothing plays. */
let stopCurrent: (() => void) | null = null;

/**
 * Plays what the server says, as the Remote asks, until it says to stop, which closes the page.
 */
export function start(context: CastReceiverContext, {origin, token}: CastMessage): void {
  const player = createTvPlayer(context.getPlayerManager(), origin, report => {
    connection.send(report);
  });
  const connection = connectScreen<TvInstruction, TvReport>(
    origin,
    `/api/tv?token=${encodeURIComponent(token)}`,
    {
      onInstruction: instruction => {
        if (instruction.kind === 'stop') {
          context.stop();
        } else {
          player.follow(instruction);
        }
      },
    },
  );

  stopCurrent = () => {
    connection.close();
    player.dispose();
  };
}

/** Leaves the server, before another cast to this TV starts. */
export function stop(): void {
  stopCurrent?.();
  stopCurrent = null;
}
