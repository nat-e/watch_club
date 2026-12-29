// Builds the mobile app's native projects, which Expo generates and Git ignores.
import {execFileSync} from 'node:child_process';
import {globSync, mkdirSync, renameSync, rmSync} from 'node:fs';
import path from 'node:path';

const APP_ROOT = path.resolve(import.meta.dirname, '..');

/** The folders that each platform's build writes in the app's native modules and dependencies, which take up to 5 GB. */
const MODULE_BUILD_FOLDERS = {
  ios: ['../../node_modules/.pnpm/*/node_modules/{*,@*/*}/apple/{.DerivedData,Products}'],
  android: [
    'modules/*/android/build',
    '../../node_modules/.pnpm/*/node_modules/{*,@*/*}/android/{build,.cxx}',
  ],
};

/**
 * Builds the app in a new native project, then deletes the project and all that the build wrote. The
 * command runs in the native project, and writes the app at `nativeOutput` there, a file or a folder. The
 * app then replaces the one at `destination`, if any.
 */
export function buildNativeApp({platform, command, nativeOutput, destination}) {
  const nativeProject = path.join(APP_ROOT, platform);

  // Stops Expo from asking questions
  process.env.CI = '1';
  // Sentry's build steps would upload the source maps and symbols, and fail without a token
  process.env.SENTRY_DISABLE_AUTO_UPLOAD = 'true';

  try {
    run(APP_ROOT, 'expo', 'prebuild', '--clean', '--platform', platform);
    run(nativeProject, ...command);

    // Moved once complete, so that an interrupted build is never used, and never loses the previous one
    mkdirSync(path.dirname(destination), {recursive: true});
    // A folder can't be renamed over another one
    rmSync(destination, {recursive: true, force: true});
    renameSync(path.join(nativeProject, nativeOutput), destination);
  } finally {
    const moduleBuildFolders = globSync(MODULE_BUILD_FOLDERS[platform], {cwd: APP_ROOT});
    for (const folder of [platform, ...moduleBuildFolders]) {
      rmSync(path.join(APP_ROOT, folder), {recursive: true, force: true});
    }
  }
}

/** Runs the command in the folder, showing its output, and throws when it fails. */
function run(folder, command, ...args) {
  execFileSync(command, args, {cwd: folder, stdio: 'inherit'});
}
