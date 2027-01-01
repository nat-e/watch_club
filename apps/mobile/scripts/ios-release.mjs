// Builds the iPhone and iPad app that we release, in the repository's tmp/ios-release, signs it and
// uploads it to TestFlight, then gives it to the testers. They're separate steps so that Apple's key
// only reaches the last two, which run none of the app's dependencies, and so that the last one can run
// again without another upload.
//
// `turbo run build:ios-release --filter=mobile` runs the first step.
// Usage: ios-release.mjs build|upload|distribute
import {execFileSync} from 'node:child_process';
import {appendFileSync, globSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {giveBuildToTesters} from './testflight.mjs';

const APP_ROOT = path.resolve(import.meta.dirname, '..');
const {version: VERSION, ios: IOS_CONFIG} = JSON.parse(
  readFileSync(path.join(APP_ROOT, 'app.json'), 'utf8'),
).expo;

const UNSIGNED_ARCHIVE = path.resolve(
  APP_ROOT,
  `../../tmp/ios-release/watchclub-${VERSION}-unsigned.xcarchive`,
);
const ARCHIVED_APP = path.join(UNSIGNED_ARCHIVE, 'Products/Applications/WatchClub.app');

const [action] = process.argv.slice(2);

switch (action) {
  case 'build':
    await buildUnsignedArchive();
    console.log(UNSIGNED_ARCHIVE);
    break;
  case 'upload':
    uploadToTestFlight();
    break;
  case 'distribute':
    await distributeToTesters();
    break;
  default:
    exitWithError('Usage: ios-release.mjs build|upload|distribute');
}

/** Builds the app without a signature, in an Xcode archive, which also holds its debug symbols. */
async function buildUnsignedArchive() {
  // Only loaded here, so that uploading can never load a package through it
  const {buildNativeApp} = await import('./native-build.mjs');

  exitIfAppHasEntitlements();

  process.env.IOS_BUILD_NUMBER = currentBuildNumber();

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

  exitIfSdWebImageLacksItsPrivacyManifest();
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
function exitIfAppHasEntitlements() {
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
function exitIfSdWebImageLacksItsPrivacyManifest() {
  // TODO: remove `buildFromSource` from package.json and this check once Expo's precompiled SDWebImage
  // has its privacy manifest. Expo has no issue about it yet
  if (globSync('**/SDWebImage.bundle/PrivacyInfo.xcprivacy', {cwd: ARCHIVED_APP}).length === 0) {
    exitWithError("SDWebImage's privacy manifest is missing from the app");
  }
}

/**
 * Signs the archive with the distribution certificate that Apple keeps for the team, and uploads it to
 * TestFlight. The App Store Connect API key in APP_STORE_CONNECT_KEY, a .p8 file's content, gives
 * access to both. It prints the build number that `distribute` needs, and sets it as the step's
 * `build-number` output in GitHub Actions.
 */
function uploadToTestFlight() {
  const {teamId, issuerId, key, keyId} = requiredEnvironment({
    teamId: 'APPLE_TEAM_ID',
    issuerId: 'APP_STORE_CONNECT_ISSUER_ID',
    key: 'APP_STORE_CONNECT_KEY',
    keyId: 'APP_STORE_CONNECT_KEY_ID',
  });
  const buildNumber = archivedBuildNumber();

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

  console.log(`Uploaded build ${buildNumber} of version ${VERSION}`);
  // biome-ignore lint/suspicious/noUndeclaredEnvVars: GitHub Actions sets it, and turbo doesn't run this
  const outputFile = process.env.GITHUB_OUTPUT;
  if (outputFile) {
    appendFileSync(outputFile, `build-number=${buildNumber}\n`);
  }
}

/**
 * Returns the build number that the archive's app has. The app's dependencies ran during the build, so
 * they could have written anything there: stops unless it looks like one of our numbers.
 */
function archivedBuildNumber() {
  const buildNumber = execFileSync(
    'plutil',
    ['-extract', 'CFBundleVersion', 'raw', path.join(ARCHIVED_APP, 'Info.plist')],
    {encoding: 'utf8'},
  ).trim();
  if (!/^\d{12}$/.test(buildNumber)) {
    exitWithError("The archive's build number isn't a date and time, such as 202612291608");
  }
  return buildNumber;
}

/** Gives the uploaded build to TestFlight's testers. Its number is in BUILD_NUMBER. */
async function distributeToTesters() {
  const {buildNumber, issuerId, key, keyId} = requiredEnvironment({
    buildNumber: 'BUILD_NUMBER',
    issuerId: 'APP_STORE_CONNECT_ISSUER_ID',
    key: 'APP_STORE_CONNECT_KEY',
    keyId: 'APP_STORE_CONNECT_KEY_ID',
  });

  await giveBuildToTesters({
    build: {bundleId: IOS_CONFIG.bundleIdentifier, version: VERSION, number: buildNumber},
    whatToTest: `See what's new in WatchClub ${VERSION}: https://github.com/nat-e/watch_club/releases/tag/v${VERSION}`,
    apiKey: {id: keyId, issuerId, privateKey: key},
  });
}

/**
 * Returns the values of environment variables, under the names that `variables` gives them, such as
 * `{keyId: 'APP_STORE_CONNECT_KEY_ID'}`. Stops when one is missing.
 */
function requiredEnvironment(variables) {
  const missingNames = Object.values(variables).filter(variable => !process.env[variable]);
  if (missingNames.length > 0) {
    exitWithError(`Set ${missingNames.join(', ')}`);
  }
  return Object.fromEntries(
    Object.entries(variables).map(([name, variable]) => [name, process.env[variable]]),
  );
}

function exitWithError(message) {
  console.error(message);
  process.exit(1);
}
