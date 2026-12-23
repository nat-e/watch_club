const {execFileSync} = require('node:child_process');
const {CAST_APP_ID} = require('@watchclub/core/playback-sessions/cast-app');

/**
 * Names the app after the worktree's branch, such as "WatchClub (axum)", to tell them apart, and
 * lets it look for the TVs around on iOS.
 */
module.exports = function appConfig({config}) {
  const branch = currentBranch();
  const {ios} = config;
  return {
    ...config,
    name: branch === 'main' || branch === '' ? config.name : `${config.name} (${branch})`,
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

/** Returns the Git branch, or an empty string outside one, such as on a build service. */
function currentBranch() {
  try {
    return execFileSync('git', ['branch', '--show-current'], {
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'ignore'],
    }).trim();
  } catch {
    return '';
  }
}
