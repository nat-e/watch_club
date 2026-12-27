/** The words for a video that can't play, which Play, the pop-up of the Versions and the Player share. */
import {hasCode} from '@watchclub/api';
import type {TFunction} from 'i18next';

/** Returns the message that says why nothing plays, from the API's error. */
export function playFailureMessage(error: unknown, t: TFunction<'core'>): string {
  // Anything but a video we don't have is worth trying again. A Play and a Screen that moves on each
  // have their own code for it
  return hasCode(error, 'not_in_library') || hasCode(error, 'not_found')
    ? t($ => $.core.player.notFound)
    : t($ => $.core.player.playFailed);
}
