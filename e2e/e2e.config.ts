/**
 * The end-to-end tests' config: they run on the web app, an iOS Simulator and an Android Emulator,
 * against the worktree's test stack. See the end-to-end tests in docs/dev.md.
 */
import {mobile} from '@e2e-dev/mobile';
import {web} from '@e2e-dev/web';
import {defineConfig} from 'e2e';
import {worktreeDevice} from './devices.ts';
import {TEST_STACK} from './stack.ts';
import {WORKTREE} from './worktree.ts';

/** The mobile app's bundle ID on iOS and package on Android, in `apps/mobile/app.json` */
const BUNDLE_ID = 'club.watch.app';

export default defineConfig({
  services: {testStack: TEST_STACK},
  targets: [
    {name: 'web', engine: web(), app: {url: WORKTREE.webUrl}},
    {
      name: 'ios',
      engine: mobile({platform: 'ios', device: worktreeDevice('ios')}),
      app: {
        bundleId: BUNDLE_ID,
        // The development build opens the test stack's Expo dev server, without the dev menu's
        // onboarding and floating button
        launchArguments: [
          '--initialUrl',
          WORKTREE.metroUrl,
          '-EXDevMenuShowsAtLaunch',
          'NO',
          '-EXDevMenuIsOnboardingFinished',
          'YES',
          '-EXDevMenuShowFloatingActionButton',
          'NO',
        ],
      },
    },
    {
      name: 'android',
      engine: mobile({platform: 'android', device: worktreeDevice('android')}),
      // Grants the development build's access to the local network, which reaches the Expo dev
      // server, without asking
      app: {bundleId: BUNDLE_ID, permissions: 'all'},
    },
  ],
  // A screen can take over 5 seconds to open on an Emulator that just started
  assertionTimeout: 15_000,
  // The tests of every target share the test stack, and a Mac is slow with two phones: one runs at a
  // time
  workers: 1,
});
