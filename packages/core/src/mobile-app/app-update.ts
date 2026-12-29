/**
 * Whether the mobile app is older than its Instance. The app compares itself with its own Instance rather
 * than with the newest release, so that nobody gets an app newer than their server.
 */

/**
 * Returns whether the Instance runs a later version than the app: `0.10.0` is later than `0.9.0`. False
 * when either isn't `major.minor.patch`.
 */
export function isAppUpdateAvailable(appVersion: string, instanceVersion: string): boolean {
  const appNumbers = versionNumbers(appVersion);
  const instanceNumbers = versionNumbers(instanceVersion);
  if (appNumbers === null || instanceNumbers === null) {
    return false;
  }

  // The first number that differs decides
  for (const [index, instanceNumber] of instanceNumbers.entries()) {
    const appNumber = appNumbers[index] ?? 0;
    if (instanceNumber !== appNumber) {
      return instanceNumber > appNumber;
    }
  }
  return false;
}

/** Returns the version's major, minor and patch numbers, or null when it isn't made of these three. */
function versionNumbers(version: string): number[] | null {
  const numbers = /^(\d+)\.(\d+)\.(\d+)$/.exec(version);
  return numbers === null ? null : numbers.slice(1).map(part => Number(part));
}
