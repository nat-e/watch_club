// Builds the mobile app's development builds, and finds them. All the worktrees share them, in the
// primary worktree's tmp/mobile-builds. Each is named after the fingerprint of the native code it was
// made from, which only changes with the native dependencies, modules and configuration.
// Usage: development-build.mjs path|build ios|android
import {execFileSync} from 'node:child_process';
import {existsSync} from 'node:fs';
import path from 'node:path';
import {createFingerprintAsync, DEFAULT_SOURCE_SKIPS, SourceSkips} from 'expo/fingerprint';
import {buildNativeApp} from './native-build.mjs';

const APP_ROOT = path.resolve(import.meta.dirname, '..');

/**
 * The command that builds the app for each platform, for this Mac's processor, in its native project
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
    nativeOutput: 'build/Build/Products/Debug-iphonesimulator/WatchClub.app',
  },
  android: {
    label: 'Android',
    extension: 'apk',
    command: [
      './gradlew',
      'assembleDebug',
      `-PreactNativeArchitectures=${process.arch === 'arm64' ? 'arm64-v8a' : 'x86_64'}`,
    ],
    nativeOutput: 'app/build/outputs/apk/debug/app-debug.apk',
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
  const {command, nativeOutput} = PLATFORMS[platform];
  buildNativeApp({platform, command, nativeOutput, destination: buildPath});
}

console.log(buildPath);

/** Returns where the platform's build of the current native code is, or goes once it's made. */
async function developmentBuildPath(platform) {
  const gitFolder = execFileSync(
    'git',
    ['rev-parse', '--path-format=absolute', '--git-common-dir'],
    {cwd: APP_ROOT, encoding: 'utf8'},
  ).trim();
  const {hash} = await createFingerprintAsync(APP_ROOT, {
    platforms: [platform],
    silent: true,
    // The scripts of package.json don't change the native code
    sourceSkips: DEFAULT_SOURCE_SKIPS | SourceSkips.PackageJsonScriptsAll,
  });
  return path.join(
    path.dirname(gitFolder),
    'tmp/mobile-builds',
    `${platform}-${hash}.${PLATFORMS[platform].extension}`,
  );
}

function exitWithError(message) {
  console.error(message);
  process.exit(1);
}
