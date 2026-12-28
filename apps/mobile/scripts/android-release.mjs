// Builds the Android app that we release, for 64-bit ARM phones and tablets, and signs it, in the
// repository's tmp/android-release. They're two steps so that the key only reaches the second one,
// which runs none of the app's dependencies.
//
// `pnpm build:android-release` runs the first step. It isn't a script of the app's package.json, as
// those are part of the fingerprint of development builds, which everyone would have to make again.
// Usage: android-release.mjs build|sign
import {execFileSync} from 'node:child_process';
import {mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {buildNativeApp} from './native-build.mjs';

const APP_ROOT = path.resolve(import.meta.dirname, '..');
const {version} = JSON.parse(readFileSync(path.join(APP_ROOT, 'app.json'), 'utf8')).expo;

const RELEASE_FOLDER = path.resolve(APP_ROOT, '../../tmp/android-release');
const UNSIGNED_APK = path.join(RELEASE_FOLDER, `watchclub-${version}-unsigned.apk`);
const SIGNED_APK = path.join(RELEASE_FOLDER, `watchclub-${version}.apk`);

const [action] = process.argv.slice(2);

switch (action) {
  case 'build':
    buildUnsignedApk();
    console.log(UNSIGNED_APK);
    break;
  case 'sign':
    signApk();
    console.log(SIGNED_APK);
    break;
  default:
    exitWithError('Usage: android-release.mjs build|sign');
}

/** Builds the APK without a signature. */
function buildUnsignedApk() {
  // Sentry's Gradle plugin would upload the source maps, and fail without a token
  process.env.SENTRY_DISABLE_AUTO_UPLOAD = 'true';

  buildNativeApp({
    platform: 'android',
    command: [
      './gradlew',
      'assembleRelease',
      '-PreactNativeArchitectures=arm64-v8a',
      // Expo's template gives Gradle barely enough memory to optimize a release
      '-Dorg.gradle.jvmargs=-Xmx4g -XX:MaxMetaspaceSize=1g',
      ...['--init-script', path.join(import.meta.dirname, 'unsigned-release.init.gradle')],
    ],
    output: 'app/build/outputs/apk/release/app-release-unsigned.apk',
    buildPath: UNSIGNED_APK,
  });
}

/**
 * Signs the APK with the key in ANDROID_KEYSTORE_BASE64, a keystore that holds only this key, whose
 * password is in ANDROID_KEYSTORE_PASSWORD. Then prints the certificate that phones will see.
 */
function signApk() {
  const {
    ANDROID_HOME: androidHome,
    ANDROID_KEYSTORE_BASE64: keystore,
    ANDROID_KEYSTORE_PASSWORD: keystorePassword,
  } = process.env;
  if (!(androidHome && keystore && keystorePassword)) {
    exitWithError(
      'Set ANDROID_HOME, ANDROID_KEYSTORE_BASE64 and ANDROID_KEYSTORE_PASSWORD to sign the app',
    );
  }
  const apksigner = latestApksigner(androidHome);

  const keystoreFolder = mkdtempSync(path.join(tmpdir(), 'watchclub-keystore-'));
  try {
    const keystorePath = path.join(keystoreFolder, 'release.keystore');
    writeFileSync(keystorePath, Buffer.from(keystore, 'base64'), {mode: 0o600});
    execFileSync(
      apksigner,
      [
        'sign',
        ...['--ks', keystorePath, '--ks-pass', 'env:ANDROID_KEYSTORE_PASSWORD'],
        // A second file, which only speeds up installs over adb
        ...['--v4-signing-enabled', 'false'],
        ...['--out', SIGNED_APK, UNSIGNED_APK],
      ],
      {stdio: 'inherit'},
    );
  } finally {
    rmSync(keystoreFolder, {recursive: true, force: true});
  }

  execFileSync(apksigner, ['verify', '--print-certs', SIGNED_APK], {stdio: 'inherit'});
}

/** Returns the path of apksigner in the latest build tools of the Android SDK. */
function latestApksigner(androidHome) {
  const buildTools = path.join(androidHome, 'build-tools');
  const latestVersion = readdirSync(buildTools)
    .sort((a, b) => a.localeCompare(b, 'en', {numeric: true}))
    .at(-1);
  return path.join(buildTools, latestVersion, 'apksigner');
}

function exitWithError(message) {
  console.error(message);
  process.exit(1);
}
