/**
 * WatchClub's app on Google Cast, which every Instance shares: see `cast_receiver/`. In its own
 * file, as the mobile app's config, `app.config.js`, reads it too.
 */

/**
 * The Cast app's ID, whose receiver page Google Cast opens on the TV: the edge one, which
 * `.github/workflows/cast-receiver.yml` publishes.
 */
export const CAST_APP_ID = '8DEDC147';

/** The channel that the receiver page of every Instance listens on: it can't change. */
export const CAST_NAMESPACE = 'urn:x-cast:club.watch';

/** The message that the app that casts sends there. The page hands it to the TV's code: it can't change. */
export interface CastMessage {
  /** The Instance's address, such as `https://watch.example.com` */
  origin: string;
  /** The TV token, which connects to the server */
  token: string;
}
