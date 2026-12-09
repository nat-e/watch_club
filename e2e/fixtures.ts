/**
 * The end-to-end tests' `test`: e2e's, with fixtures that start each test signed in or signed out, on
 * every target.
 */
import {globSync} from 'node:fs';
import path from 'node:path';
import {test as base, expect} from 'e2e';
import type config from './e2e.config.ts';
import {worktree} from './worktree.ts';

/** The Instance Administrator, whom the dev seed creates. */
export const ADMIN = {username: 'admin', password: 'passw0rd'};

/** The development builds of the mobile app, from `turbo run ios` or `turbo run android`. */
const DEVELOPMENT_BUILDS = {
  ios: 'apps/mobile/ios/build/Build/Products/Debug-iphonesimulator/*.app',
  android: 'apps/mobile/android/app/build/outputs/apk/debug/app-debug.apk',
};

/** The fixtures of a test that opens the app. */
interface AppFixtures {
  /**
   * Opens the app: the web app's root, or the development build on the test stack's Expo dev server.
   */
  openApp: () => Promise<void>;
  /** Opens the app signed in as the Instance Administrator, on Home. */
  signedIn: undefined;
  /** Opens the app signed out, on the sign-in screen. */
  signedOut: undefined;
}

/** The fixtures that prepare a worker's device. */
interface DeviceFixtures {
  /** Installs the development build on the device, once per run: a no-op on web. */
  developmentBuild: undefined;
}

export const test = base.extend<AppFixtures, DeviceFixtures, typeof config>({
  developmentBuild: [
    async ({device, platform}, use) => {
      if (platform === 'ios' || platform === 'android') {
        await device.installApp(developmentBuild(platform));
      }
      await use(undefined);
    },
    {scope: 'worker', auto: true},
  ],

  openApp: async ({app, device, platform}, use) => {
    await use(async () => {
      switch (platform) {
        case 'web':
          await app.open('/');
          return;
        // From the target's launch arguments
        case 'ios':
          await app.open();
          return;
        // Its launcher doesn't read launch arguments
        case 'android':
          await app.open();
          await device.openLink(
            `exp+watchclub://expo-development-client/?url=${encodeURIComponent(androidMetroUrl())}`,
          );
          return;
      }
    });
  },

  signedIn: async ({openApp, screen}, use) => {
    await openApp();
    const signIn = screen.getByRole('button', 'Sign in');
    const home = screen.getByRole('heading', 'Home');
    await expect(signIn.or(home)).toBeVisible();
    if (await signIn.isVisible()) {
      await screen.getByLabel('Username').fill(ADMIN.username);
      await screen.getByLabel('Password').fill(ADMIN.password);
      await signIn.tap();
    }
    await expect(home).toBeVisible();
    await use(undefined);
  },

  signedOut: async ({app, device, platform, openApp, screen}, use) => {
    // The app keeps its session token in secure storage, which is the keychain on iOS
    if (platform === 'ios') {
      await device.clearKeychain();
    }
    if (platform === 'ios' || platform === 'android') {
      await app.clearState();
    }
    await openApp();
    await expect(screen.getByRole('button', 'Sign in')).toBeVisible();
    await use(undefined);
  },
});

/** Returns the test stack's Expo dev server as the Android Emulator reaches it, through its host. */
function androidMetroUrl(): string {
  const url = new URL(worktree.metroUrl);
  url.hostname = '10.0.2.2';
  return url.toString();
}

/**
 * Returns the path of the mobile app's development build for the platform: the worktree's own, from
 * a branch that changed native code, or else the primary worktree's.
 */
function developmentBuild(platform: keyof typeof DEVELOPMENT_BUILDS): string {
  for (const root of [worktree.root, worktree.primaryRoot]) {
    const [build] = globSync(DEVELOPMENT_BUILDS[platform], {cwd: root});
    if (build !== undefined) {
      return path.join(root, build);
    }
  }
  throw new Error(
    `No development build for ${platform}: build it with \`turbo run ${platform} --filter=mobile\``,
  );
}
