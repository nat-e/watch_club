// Builds the iPhone and iPad app that we release, in the repository's tmp/ios-release, then signs it
// and uploads it to TestFlight. They're two steps so that Apple's key only reaches the second one,
// which runs none of the app's dependencies.
//
// `turbo run build:ios-release --filter=mobile` runs the first step.
// Usage: ios-release.mjs build|upload
import {execFileSync} from 'node:child_process';
import {globSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import path from 'node:path';

const APP_ROOT = path.resolve(import.meta.dirname, '..');
const VERSION = JSON.parse(readFileSync(path.join(APP_ROOT, 'app.json'), 'utf8')).expo.version;

const UNSIGNED_ARCHIVE = path.resolve(
  APP_ROOT,
  `../../tmp/ios-release/watchclub-${VERSION}-unsigned.xcarchive`,
);

const [action] = process.argv.slice(2);

switch (action) {
  case 'build':
    await buildUnsignedArchive();
    console.log(UNSIGNED_ARCHIVE);
    break;
  case 'upload':
    uploadToTestFlight();
    break;
  default:
    exitWithError('Usage: ios-release.mjs build|upload');
}

/** Builds the app without a signature, in an Xcode archive, which also holds its debug symbols. */
async function buildUnsignedArchive() {
  // Only loaded here, so that uploading can never load a package through it
  const {buildNativeApp} = await import('./native-build.mjs');

  checkEntitlements();

  // Sentry's build phases would upload the source maps and symbols, and fail without a token
  process.env.SENTRY_DISABLE_AUTO_UPLOAD = 'true';
  process.env.IOS_BUILD_NUMBER = currentBuildNumber();

  // Moving a new archive over an old one fails
  rmSync(UNSIGNED_ARCHIVE, {recursive: true, force: true});
  buildNativeApp({
    platform: 'ios',
    command: [
      ...['xcodebuild', 'archive'],
      ...['-workspace', 'WatchClub.xcworkspace', '-scheme', 'WatchClub'],
      ...['-configuration', 'Release', '-destination', 'generic/platform=iOS'],
      ...['-derivedDataPath', 'build', '-archivePath', 'build/WatchClub.xcarchive'],
      'CODE_SIGNING_ALLOWED=NO',
      '-quiet',
    ],
    nativeOutput: 'build/WatchClub.xcarchive',
    destination: UNSIGNED_ARCHIVE,
  });

  checkPrivacyManifests();
}

/**
 * Returns the build's number: its date and time in UTC, such as 202612291608, as Apple only accepts a
 * later number than the version's previous builds.
 */
function currentBuildNumber() {
  return new Date().toISOString().replaceAll(/\D/g, '').slice(0, 'yyyyMMddHHmm'.length);
}

/**
 * Stops when the app has entitlements, such as push notifications: Xcode reads them from the archive's
 * signature, so signing an unsigned archive would silently leave them out. To add one, first sign the
 * archive with them and no identity: `codesign --sign - --entitlements`.
 */
function checkEntitlements() {
  const config = JSON.parse(
    execFileSync('expo', ['config', '--type', 'introspect', '--json'], {
      cwd: APP_ROOT,
      encoding: 'utf8',
    }),
  );
  const entitlements = Object.keys(config.ios.entitlements ?? {});
  if (entitlements.length > 0) {
    exitWithError(`The released app would lose its entitlements: ${entitlements.join(', ')}`);
  }
}

/**
 * Stops when SDWebImage, which draws the app's images, lacks its privacy manifest, as Apple refuses the
 * app without it. Expo's precompiled copy leaves it out, so package.json has the packages that use it
 * built from source.
 */
function checkPrivacyManifests() {
  const appFolder = path.join(UNSIGNED_ARCHIVE, 'Products/Applications/WatchClub.app');
  if (globSync('**/SDWebImage.bundle/PrivacyInfo.xcprivacy', {cwd: appFolder}).length === 0) {
    exitWithError("SDWebImage's privacy manifest is missing from the app");
  }
}

/**
 * Signs the archive with the distribution certificate that Apple keeps for the team, and uploads it to
 * TestFlight. The App Store Connect API key in APP_STORE_CONNECT_KEY, a .p8 file's content, gives
 * access to both.
 */
function uploadToTestFlight() {
  const {
    APPLE_TEAM_ID: teamId,
    APP_STORE_CONNECT_ISSUER_ID: issuerId,
    APP_STORE_CONNECT_KEY: key,
    APP_STORE_CONNECT_KEY_ID: keyId,
  } = process.env;
  if (!(teamId && issuerId && key && keyId)) {
    exitWithError(
      'Set APPLE_TEAM_ID, APP_STORE_CONNECT_ISSUER_ID, APP_STORE_CONNECT_KEY and APP_STORE_CONNECT_KEY_ID to upload the app',
    );
  }

  const exportOptions = {
    method: 'app-store-connect',
    destination: 'upload',
    signingStyle: 'automatic',
    // biome-ignore lint/style/useNamingConvention: Xcode names it
    teamID: teamId,
    // Xcode would otherwise replace the build number
    manageAppVersionAndBuildNumber: false,
  };

  const exportFolder = mkdtempSync(path.join(tmpdir(), 'watchclub-export-'));
  try {
    const keyPath = path.join(exportFolder, 'key.p8');
    writeFileSync(keyPath, key, {mode: 0o600});
    const exportOptionsPath = path.join(exportFolder, 'options.plist');
    execFileSync('plutil', ['-convert', 'xml1', '-o', exportOptionsPath, '-'], {
      input: JSON.stringify(exportOptions),
    });

    execFileSync(
      'xcodebuild',
      [
        ...['-exportArchive', '-archivePath', UNSIGNED_ARCHIVE],
        ...['-exportOptionsPlist', exportOptionsPath, '-exportPath', exportFolder],
        // Creates the certificate and the provisioning profile when they're missing or expired
        '-allowProvisioningUpdates',
        ...['-authenticationKeyPath', keyPath, '-authenticationKeyID', keyId],
        ...['-authenticationKeyIssuerID', issuerId],
      ],
      {stdio: 'inherit'},
    );
  } finally {
    rmSync(exportFolder, {recursive: true, force: true});
  }
}

function exitWithError(message) {
  console.error(message);
  process.exit(1);
}
