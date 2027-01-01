// Builds the Android app that we release, for 64-bit ARM phones and tablets, and signs it, in the
// repository's tmp/android-release. They're two steps so that the key only reaches the second one,
// which runs none of the app's dependencies. A third step checks that Google lists the app's key
// as ours, which phones require before they install it.
//
// `turbo run build:android-release --filter=mobile` runs the first step.
// Usage: android-release.mjs build|sign|check-registration
import {execFileSync} from 'node:child_process';
import {mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import path from 'node:path';

const APP_ROOT = path.resolve(import.meta.dirname, '..');
const EXPO_CONFIG = JSON.parse(readFileSync(path.join(APP_ROOT, 'app.json'), 'utf8')).expo;
const VERSION = EXPO_CONFIG.version;
const PACKAGE_NAME = EXPO_CONFIG.android.package;

const RELEASE_FOLDER = path.resolve(APP_ROOT, '../../tmp/android-release');
const UNSIGNED_APK = path.join(RELEASE_FOLDER, `watchclub-${VERSION}-unsigned.apk`);
const SIGNED_APK = path.join(RELEASE_FOLDER, `watchclub-${VERSION}.apk`);

const [action] = process.argv.slice(2);

switch (action) {
  case 'build':
    await buildUnsignedApk();
    console.log(UNSIGNED_APK);
    break;
  case 'sign':
    signApk();
    console.log(SIGNED_APK);
    break;
  case 'check-registration':
    await checkRegistration();
    break;
  default:
    exitWithError('Usage: android-release.mjs build|sign|check-registration');
}

/** Builds the APK without a signature. */
async function buildUnsignedApk() {
  // Only loaded here, so that signing can never load a package through it
  const {buildNativeApp} = await import('./native-build.mjs');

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
    nativeOutput: 'app/build/outputs/apk/release/app-release-unsigned.apk',
    destination: UNSIGNED_APK,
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

/**
 * Fails unless the signed APK's package name and key are registered to us in Android developer
 * verification, with the Android Developer ID Status API key in
 * ANDROID_DEVELOPER_ID_STATUS_API_KEY. Otherwise, phones would only install it after their owner
 * turns on the setting for apps from unverified developers, which takes a day.
 * See https://developer.android.com/developer-verification/guides/check-registration-status
 */
async function checkRegistration() {
  const {ANDROID_HOME: androidHome, ANDROID_DEVELOPER_ID_STATUS_API_KEY: apiKey} = process.env;
  if (!(androidHome && apiKey)) {
    exitWithError(
      'Set ANDROID_HOME and ANDROID_DEVELOPER_ID_STATUS_API_KEY to check the registration',
    );
  }
  const certificateFingerprint = signingCertificateFingerprint(latestApksigner(androidHome));

  const url = new URL(
    `https://androiddeveloperidstatus.googleapis.com/v1/packages/${PACKAGE_NAME}/packageRegistrationStatus:check`,
  );
  url.searchParams.set('certificateFingerprint', certificateFingerprint);
  const response = await fetch(url, {headers: {'X-Goog-Api-Key': apiKey}});
  const body = await response.json();
  if (!response.ok) {
    exitWithError(
      `Google could not check the registration: ${body.error?.status} ${body.error?.message}`,
    );
  }

  // The other states are NOT_REGISTERED, and REGISTERED_WITH_ANOTHER_CERTIFICATE_FINGERPRINT when
  // the APK was signed with another key than the one we registered
  if (body.state !== 'REGISTERED') {
    exitWithError(
      `${PACKAGE_NAME} with the key ${certificateFingerprint} is ${body.state} in Android developer verification`,
    );
  }
  console.log(`${PACKAGE_NAME} with the key ${certificateFingerprint} is registered`);
}

/** Returns the SHA-256 fingerprint of the certificate that signs the APK, in lowercase hex. */
function signingCertificateFingerprint(apksigner) {
  const certificates = execFileSync(apksigner, ['verify', '--print-certs', SIGNED_APK], {
    encoding: 'utf8',
  });
  const fingerprints = [...certificates.matchAll(/certificate SHA-256 digest: ([0-9a-f]{64})/g)];
  // The APK only has one signer, which signApk gives it
  if (fingerprints.length !== 1) {
    exitWithError(`Expected one signer in ${SIGNED_APK}, found ${fingerprints.length}`);
  }
  return fingerprints[0][1];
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
