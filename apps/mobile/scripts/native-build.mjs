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
 * Builds the app at the path, in a new native project, then deletes the project and all that the build
 * wrote. The command runs in the native project, and writes the app at `output` there.
 */
export function buildNativeApp({platform, command, output, buildPath}) {
  const nativeProject = path.join(APP_ROOT, platform);

  // Stops Expo from asking questions
  process.env.CI = '1';

  try {
    run(APP_ROOT, 'expo', 'prebuild', '--clean', '--platform', platform);
    run(nativeProject, ...command);

    // Moved once complete, so that an interrupted build is never used
    mkdirSync(path.dirname(buildPath), {recursive: true});
    renameSync(path.join(nativeProject, output), buildPath);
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
