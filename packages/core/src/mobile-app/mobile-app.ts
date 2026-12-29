/**
 * The mobile app as its Instance offers it: where to download it, whether an installed one is out of date,
 * and the link that opens it to sign in.
 */

/** A system the mobile app is made for. iPads run the iPhone's app. */
export type MobilePlatform = 'android' | 'ios';

/**
 * TestFlight's public link, where Apple has the User install TestFlight, then the iPhone and iPad app.
 *
 * TODO: replace it before the first iPhone release, with the link that App Store Connect gives the public
 * group of testers. `.invalid` addresses never open.
 */
const TESTFLIGHT_PUBLIC_LINK = 'https://testflight.invalid/replace-with-the-public-link';

/**
 * Returns the URL where the User gets the platform's app: on Android, the app in this version, which is the
 * Instance's, and on iPhones and iPads, TestFlight, which only offers the newest version.
 */
export function appDownloadUrl(platform: MobilePlatform, version: string): string {
  switch (platform) {
    // GitHub's "latest" address would skip our releases, which are marked as pre-releases
    case 'android':
      return `https://github.com/nat-e/watch_club/releases/download/v${version}/watchclub-${version}.apk`;
    case 'ios':
      return TESTFLIGHT_PUBLIC_LINK;
  }
}

/** The app in the version of its Instance, for one that's older. */
interface AppUpdate {
  version: string;
  downloadUrl: string;
}

/**
 * Returns the update for an app that's older than its Instance, or null when it isn't, or when either
 * version isn't `major.minor.patch`. The app follows its own Instance rather than the newest release, so that
 * nobody is sent to an app newer than their server. TestFlight can get the version a day or two late.
 */
export function availableAppUpdate(
  platform: MobilePlatform,
  appVersion: string,
  instanceVersion: string,
): AppUpdate | null {
  return isLaterVersion(instanceVersion, appVersion)
    ? {version: instanceVersion, downloadUrl: appDownloadUrl(platform, instanceVersion)}
    : null;
}

/** Returns whether the version is later than the other one: `0.10.0` is later than `0.9.0`. */
function isLaterVersion(version: string, otherVersion: string): boolean {
  const numbers = versionNumbers(version);
  const otherNumbers = versionNumbers(otherVersion);
  if (numbers === null || otherNumbers === null) {
    return false;
  }

  // The first number that differs decides
  for (const [index, number] of numbers.entries()) {
    const otherNumber = otherNumbers[index] ?? 0;
    if (number !== otherNumber) {
      return number > otherNumber;
    }
  }
  return false;
}

/** Returns the version's major, minor and patch numbers, or null when it isn't made of these three. */
function versionNumbers(version: string): number[] | null {
  const numbers = /^(\d+)\.(\d+)\.(\d+)$/.exec(version);
  return numbers === null ? null : numbers.slice(1).map(part => Number(part));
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
    // Names our app, by its ID in app.json, so that the browser gives the token to no other one
    case 'android':
      return `intent://${screen}#Intent;scheme=watchclub;package=io.klabs.watchclub;S.browser_fallback_url=${encodeURIComponent(notInstalledUrl)};end`;
    case 'ios':
      return `watchclub://${screen}`;
  }
}
