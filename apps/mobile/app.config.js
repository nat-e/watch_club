const {CAST_APP_IDS} = require('@watchclub/core/playback-sessions/cast-app');

/** Lets the app look for the TVs around on iOS. */
module.exports = function appConfig({config}) {
  const {ios} = config;
  return {
    ...config,
    ios: {
      ...ios,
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
