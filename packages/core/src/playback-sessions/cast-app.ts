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
