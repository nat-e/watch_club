/**
 * WatchClub's apps on Google Cast, which every Instance shares: see `cast_receiver/`. In their own
 * file, as the mobile app's config, `app.config.js`, reads them too.
 */

/**
 * The IDs of the Cast apps, one for each kind of build, whose receiver page Google Cast opens on the
 * TV. `.github/workflows/cast-receiver.yml` publishes their pages.
 */
export const CAST_APP_IDS = {
  /** The test Cast app, which only opens on TVs registered in the Google Cast console */
  development: '8DEDC147',
  /** The published Cast app, which opens on any TV */
  production: 'C95418C7',
};

/** The channel that the receiver page of every Instance listens on: it can't change. */
export const CAST_NAMESPACE = 'urn:x-cast:club.watch';

/** The message that the app that casts sends there. The page hands it to the TV's code: it can't change. */
export interface CastMessage {
  /** The Instance's address, such as `https://watch.example.com` */
  origin: string;
  /** The Screen token of the TV, which connects it to the server */
  token: string;
}
