// Builds the mobile app's development builds, and finds them. All the worktrees share them, in the
// primary worktree's tmp/mobile-builds. Each is named after the fingerprint of the native code it was
// made from, which only changes with the native dependencies, modules and configuration.
// Usage: development-build.mjs path|build ios|android
import {execFileSync} from 'node:child_process';
import {existsSync, globSync, mkdirSync, renameSync, rmSync} from 'node:fs';
import path from 'node:path';
import {createFingerprintAsync} from 'expo/fingerprint';

const APP_ROOT = path.resolve(import.meta.dirname, '..');

/**
 * The command that builds the app for each platform, for this Mac's processor, in its native project,
 * and the folders that it writes in the app's native modules and dependencies, which take up to 5 GB
 */
const PLATFORMS = {
  ios: {
    label: 'iOS',
    extension: 'app',
    command: [
      'xcodebuild',
      ...['-workspace', 'WatchClub.xcworkspace', '-scheme', 'WatchClub'],
      ...['-configuration', 'Debug', '-sdk', 'iphonesimulator'],
      ...['-destination', 'generic/platform=iOS Simulator'],
      // In the native project rather than Xcode's own folder, to be deleted with it
      ...['-derivedDataPath', 'build'],
      `ARCHS=${process.arch === 'arm64' ? 'arm64' : 'x86_64'}`,
      '-quiet',
    ],
    output: 'build/Build/Products/Debug-iphonesimulator/WatchClub.app',
    moduleBuildFolders: [
      '../../node_modules/.pnpm/*/node_modules/{*,@*/*}/apple/{.DerivedData,Products}',
    ],
  },
  android: {
    label: 'Android',
    extension: 'apk',
    command: [
      './gradlew',
      'assembleDebug',
      `-PreactNativeArchitectures=${process.arch === 'arm64' ? 'arm64-v8a' : 'x86_64'}`,
    ],
    output: 'app/build/outputs/apk/debug/app-debug.apk',
    moduleBuildFolders: [
      'modules/*/android/build',
      '../../node_modules/.pnpm/*/node_modules/{*,@*/*}/android/{build,.cxx}',
    ],
  },
};

const [action, platform] = process.argv.slice(2);

if (!['path', 'build'].includes(action) || !Object.hasOwn(PLATFORMS, platform)) {
  exitWithError('Usage: development-build.mjs path|build ios|android');
}

const buildPath = await developmentBuildPath(platform);
if (!existsSync(buildPath)) {
  if (action === 'path') {
    exitWithError(
      `No ${PLATFORMS[platform].label} build of this native code yet: run turbo run build:${platform} --filter=mobile`,
    );
  }
  buildApp(platform, buildPath);
}

console.log(buildPath);

/** Returns where the platform's build of the current native code is, or goes once it's made. */
async function developmentBuildPath(platform) {
  const gitFolder = execFileSync(
    'git',
    ['rev-parse', '--path-format=absolute', '--git-common-dir'],
    {cwd: APP_ROOT, encoding: 'utf8'},
  ).trim();
  const {hash} = await createFingerprintAsync(APP_ROOT, {platforms: [platform], silent: true});
  return path.join(
    path.dirname(gitFolder),
    'tmp/mobile-builds',
    `${platform}-${hash}.${PLATFORMS[platform].extension}`,
  );
}

/**
 * Builds the app at the path, in a new native project, then deletes the project and all that the build
 * wrote.
 */
function buildApp(platform, buildPath) {
  const {command, output, moduleBuildFolders} = PLATFORMS[platform];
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
    for (const folder of [platform, ...globSync(moduleBuildFolders, {cwd: APP_ROOT})]) {
      rmSync(path.join(APP_ROOT, folder), {recursive: true, force: true});
    }
  }
}

/** Runs the command in the folder, showing its output, and throws when it fails. */
function run(folder, command, ...args) {
  execFileSync(command, args, {cwd: folder, stdio: 'inherit'});
}

function exitWithError(message) {
  console.error(message);
  process.exit(1);
}
