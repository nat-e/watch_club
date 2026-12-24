const {CAST_APP_ID} = require('@watchclub/core/playback-sessions/cast-app');

/** Lets the app look for the TVs around on iOS. */
module.exports = function appConfig({config}) {
  const {ios} = config;
  return {
    ...config,
    ios: {
      ...ios,
      infoPlist: {
        ...ios.infoPlist,
        // biome-ignore lint/style/useNamingConvention: iOS names it
        NSBonjourServices: ['_googlecast._tcp', `_${CAST_APP_ID}._googlecast._tcp`],
      },
    },
  };
};
