/**
 * The mobile app's development builds, which `turbo run ios --filter=mobile` and
 * `turbo run android --filter=mobile` make.
 */
import {execFileSync} from 'node:child_process';
import {globSync, statSync} from 'node:fs';
import os from 'node:os';
import path from 'node:path';

/** This worktree's root, whose own builds come first */
const WORKTREE_ROOT = path.resolve(import.meta.dirname, '..');

/** The primary worktree's root, whose builds the other worktrees share */
const PRIMARY_ROOT = path.dirname(
  execFileSync('git', ['rev-parse', '--path-format=absolute', '--git-common-dir'], {
    cwd: WORKTREE_ROOT,
    encoding: 'utf8',
  }).trim(),
);

/** Where Xcode builds the projects, in a folder per project with an `info.plist` that names it */
const XCODE_DERIVED_DATA = path.join(os.homedir(), 'Library/Developer/Xcode/DerivedData');

/** Gradle's debug build, under the repository's root */
const ANDROID_BUILD = 'apps/mobile/android/app/build/outputs/apk/debug/app-debug.apk';

/**
 * Returns the path of the latest development build for the platform: the worktree's own, from a
 * branch that changed native code, or else the primary worktree's. Throws when neither has one.
 */
export function developmentBuild(platform: 'ios' | 'android'): string {
  for (const root of new Set([WORKTREE_ROOT, PRIMARY_ROOT])) {
    const build = platform === 'ios' ? iosBuild(root) : androidBuild(root);
    if (build !== undefined) {
      return build;
    }
  }
  throw new Error(
    `No development build for ${platform}: build it with \`turbo run ${platform} --filter=mobile\``,
  );
}

/** Returns the latest Simulator build of the repository's iOS project, if Xcode has one. */
function iosBuild(root: string): string | undefined {
  const project = path.join(root, 'apps/mobile/ios/');
  const builds = globSync('*/info.plist', {cwd: XCODE_DERIVED_DATA})
    .map(info => path.join(XCODE_DERIVED_DATA, info))
    .filter(info => workspacePath(info).startsWith(project))
    .flatMap(info =>
      globSync('Build/Products/Debug-iphonesimulator/*.app', {cwd: path.dirname(info)}).map(app =>
        path.join(path.dirname(info), app),
      ),
    );
  return builds.sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs)[0];
}

/** Returns the Android debug build of the repository, if Gradle has made one. */
function androidBuild(root: string): string | undefined {
  const [build] = globSync(ANDROID_BUILD, {cwd: root});
  return build === undefined ? undefined : path.join(root, build);
}

/** Returns the project that a DerivedData folder of Xcode builds, from its `info.plist`. */
function workspacePath(info: string): string {
  try {
    return execFileSync('plutil', ['-extract', 'WorkspacePath', 'raw', info], {
      encoding: 'utf8',
    }).trim();
  } catch {
    return '';
  }
}
