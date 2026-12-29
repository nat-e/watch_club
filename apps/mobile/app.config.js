const {CAST_APP_IDS} = require('@watchclub/core/playback-sessions/cast-app');

/** Numbers the app's builds, and lets the app look for the TVs around on iOS. */
module.exports = function appConfig({config}) {
  const {android, ios, version} = config;
  return {
    ...config,
    android: {...android, versionCode: androidVersionCode(version)},
    ios: {
      ...ios,
      // Only set for releases, by ios-release.mjs: a number that changes would make every worktree build
      // its development build again
      // biome-ignore lint/suspicious/noUndeclaredEnvVars: the script sets it itself, within turbo's task
      buildNumber: process.env.IOS_BUILD_NUMBER,
      infoPlist: {
        ...ios.infoPlist,
        // Both Cast apps, as Expo reads this config without knowing which kind of build it's for
        // biome-ignore lint/style/useNamingConvention: iOS names it
        NSBonjourServices: [
          '_googlecast._tcp',
          ...Object.values(CAST_APP_IDS).map(castAppId => `_${castAppId}._googlecast._tcp`),
        ],
      },
    },
  };
};

/**
 * Returns the number that Android compares to tell which of two versions is the later one: `0.3.1` gives
 * `3001`. Throws when the version can't have one of its own.
 */
function androidVersionCode(version) {
  const numbers = /^(\d+)\.(\d{1,3})\.(\d{1,3})$/.exec(version);
  if (numbers === null) {
    throw new Error(`The app's version must be major.minor.patch, up to 999 each: ${version}`);
  }
  const [major, minor, patch] = numbers.slice(1).map(part => Number(part));
  return major * 1_000_000 + minor * 1_000 + patch;
}
