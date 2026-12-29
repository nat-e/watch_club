/**
 * The links that download the mobile app, from the Get the app page and from the app itself, and the one
 * that opens it to sign in to the Instance.
 */

/** A system the mobile app is made for. iPads run the iPhone's app. */
export type MobilePlatform = 'android' | 'ios';

/** Returns the URL that downloads the Android app, in this version, which is the Instance's. */
export function androidDownloadUrl(version: string): string {
  // GitHub's "latest" address would skip our releases, which are marked as pre-releases
  return `https://github.com/nat-e/watch_club/releases/download/v${version}/watchclub-${version}.apk`;
}

/**
 * Returns the URL that downloads the platform's app, in this version, which is the Instance's, or null for
 * iPhones and iPads, whose app isn't available yet.
 */
export function appDownloadUrl(platform: MobilePlatform, version: string): string | null {
  switch (platform) {
    case 'android':
      return androidDownloadUrl(version);
    case 'ios':
      return null;
  }
}

/** The Instance that the app signs in to once it opens, and the page for when it can't open. */
interface AppSignInDestination {
  /** The Instance's address, such as `https://watchclub.example.com` */
  instanceUrl: string;
  /** The token of the User's App Sign-In Link */
  token: string;
  /** The page that says the app isn't installed, which only Android's browsers go to */
  notInstalledUrl: string;
}

/**
 * Returns the URL that opens the platform's app on its `open` screen, which asks the User to confirm,
 * then signs them in. It only works from a link that the User taps.
 */
export function openAppUrl(
  platform: MobilePlatform,
  {instanceUrl, token, notInstalledUrl}: AppSignInDestination,
): string {
  // As parameters rather than after a `#`, which Expo Router drops. This address never reaches a
  // server
  const screen = `open?${new URLSearchParams({address: instanceUrl, token}).toString()}`;
  switch (platform) {
    // Names our app, so that the browser gives the token to no other one
    case 'android':
      return `intent://${screen}#Intent;scheme=watchclub;package=club.watch.app;S.browser_fallback_url=${encodeURIComponent(notInstalledUrl)};end`;
    case 'ios':
      return `watchclub://${screen}`;
  }
}
