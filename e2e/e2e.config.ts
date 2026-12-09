/**
 * The end-to-end tests' config: they run on the web app, an iOS Simulator and an Android Emulator,
 * against the worktree's test stack. See the end-to-end tests in docs/dev.md.
 */
import {mobile} from '@e2e-dev/mobile';
import {web} from '@e2e-dev/web';
import {defineConfig} from 'e2e';
import {testStack} from './stack.ts';
import {worktree} from './worktree.ts';

/** The mobile app's bundle ID on iOS and package on Android, in `apps/mobile/app.json` */
const BUNDLE_ID = 'club.watch.app';

export default defineConfig({
  services: {testStack},
  targets: [
    {name: 'web', engine: web(), app: {url: worktree.webUrl}},
    {
      name: 'ios',
      engine: mobile({platform: 'ios', device: worktree.device}),
      app: {
        bundleId: BUNDLE_ID,
        // The development build opens the test stack's Expo dev server, without the dev menu's
        // onboarding and floating button
        launchArguments: [
          '--initialUrl',
          worktree.metroUrl,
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
      engine: mobile({platform: 'android', device: worktree.device}),
      // Grants the development build's access to the local network, which reaches the Expo dev
      // server, without asking
      app: {bundleId: BUNDLE_ID, permissions: 'all'},
    },
  ],
  // The tests of every target share the test stack's database, and some change the data they read,
  // such as the Instance Administrator's language: one runs at a time
  workers: 1,
});
